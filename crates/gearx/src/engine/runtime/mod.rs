//! Window-less engine runtime.
//!
//! `EngineRuntime` owns the `World`, the per-phase `Schedule`s, the
//! frame clock and the deferred command queue. Frontends (desktop
//! window, editor viewport, headless tests) drive it by calling
//! [`EngineRuntime::tick`] once per frame and [`EngineRuntime::render_to`]
//! with whatever render target they own.
//!
//! Frame phases run in this order:
//!
//! ```text
//! Input -> PreUpdate -> FixedUpdate* -> Update -> PostUpdate -> [commands] -> Extract
//! Render (on demand, via render_to)
//! ```
//!
//! `FixedUpdate` runs zero or more times per frame depending on the
//! accumulated delta, capped by `max_fixed_steps_per_frame`.

mod command;
mod time;

pub use command::CommandQueue;
pub use time::EngineTime;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleLabel};
use bevy_ecs::system::ScheduleSystem;

use crate::engine::ecs::FrameTime;
use crate::engine::input::InputState;

/// Upper bound on the wall-clock delta fed into one frame. Prevents a
/// long stall (window drag, breakpoint) from producing a huge fixed
/// step backlog.
const MAX_FRAME_DT: f32 = 0.25;

/// The canonical frame phases. Systems are registered against one of
/// these labels; `EngineRuntime` runs them in declaration order.
#[derive(ScheduleLabel, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FramePhase {
    Input,
    PreUpdate,
    FixedUpdate,
    #[default]
    Update,
    PostUpdate,
    Extract,
    Render,
}

impl FramePhase {
    pub const ALL: [Self; 7] = [
        Self::Input,
        Self::PreUpdate,
        Self::FixedUpdate,
        Self::Update,
        Self::PostUpdate,
        Self::Extract,
        Self::Render,
    ];
}

/// Borrowed view a `Module` sees when it registers into the runtime.
pub struct RuntimeBuilder<'a> {
    world: &'a mut World,
}

impl<'a> RuntimeBuilder<'a> {
    pub fn new(world: &'a mut World) -> Self {
        Self { world }
    }

    /// Direct world access for resource / component setup.
    pub fn world(&mut self) -> &mut World {
        self.world
    }

    pub fn insert_resource<R: Resource>(&mut self, value: R) {
        self.world.insert_resource(value);
    }

    /// Register systems into one frame phase.
    pub fn add_systems<M>(
        &mut self,
        phase: FramePhase,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) {
        let mut schedules = self.world.resource_mut::<Schedules>();
        schedules.entry(phase).add_systems(systems);
    }
}

/// The engine core: world + schedules + clock + command queue.
pub struct EngineRuntime {
    world: World,
    commands: CommandQueue,
    fixed_accumulator: f32,
    max_fixed_steps_per_frame: u32,
    #[cfg(feature = "agent-module")]
    installed_modules: Vec<std::sync::Arc<dyn crate::engine::kernel::module::Module>>,
}

impl Default for EngineRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineRuntime {
    pub fn new() -> Self {
        Self::with_fixed_dt(1.0 / 60.0)
    }

    pub fn with_fixed_dt(fixed_dt: f32) -> Self {
        Self::with_world(World::new(), fixed_dt)
    }

    /// Build a runtime around an existing world, registering the frame
    /// schedules and core resources (`EngineTime`, `FrameTime`,
    /// `InputState`). Used by the editor's play-world clone (E1.8).
    pub fn with_world(mut world: World, fixed_dt: f32) -> Self {
        let fixed_dt = fixed_dt.max(1e-6);
        for phase in FramePhase::ALL {
            world.add_schedule(Schedule::new(phase));
        }
        world.insert_resource(EngineTime::new(fixed_dt));
        world.insert_resource(FrameTime(fixed_dt));
        world.insert_resource(InputState::default());

        Self {
            world,
            commands: CommandQueue::new(),
            fixed_accumulator: 0.0,
            max_fixed_steps_per_frame: 8,
            #[cfg(feature = "agent-module")]
            installed_modules: Vec::new(),
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn time(&self) -> &EngineTime {
        self.world.resource::<EngineTime>()
    }

    pub fn input(&self) -> &InputState {
        self.world.resource::<InputState>()
    }

    /// Mutate the live input state. Frontends call this directly from
    /// their event handlers; there is no per-frame clone into ECS.
    pub fn input_mut(&mut self) -> &mut InputState {
        self.world
            .get_resource_mut::<InputState>()
            .expect("EngineRuntime always registers InputState")
            .into_inner()
    }

    pub fn commands_mut(&mut self) -> &mut CommandQueue {
        &mut self.commands
    }

    /// Timestep used by `FixedUpdate`.
    pub fn fixed_dt(&self) -> f32 {
        self.time().fixed_delta_time
    }

    pub fn set_fixed_dt(&mut self, dt: f32) {
        let dt = dt.max(1e-6);
        self.world.resource_mut::<EngineTime>().fixed_delta_time = dt;
    }

    pub fn set_max_fixed_steps_per_frame(&mut self, max: u32) {
        self.max_fixed_steps_per_frame = max.max(1);
    }

    /// Register systems into a phase without going through a `Module`.
    pub fn add_systems<M>(
        &mut self,
        phase: FramePhase,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) {
        let mut schedules = self.world.resource_mut::<Schedules>();
        schedules.entry(phase).add_systems(systems);
    }

    /// Run one `Module::register` pass against the runtime world and
    /// remember the module as installed. Re-installing the same id is
    /// ignored, so frontends can call this defensively.
    #[cfg(feature = "agent-module")]
    pub fn install_module(
        &mut self,
        module: std::sync::Arc<dyn crate::engine::kernel::module::Module>,
    ) {
        let id = module.manifest().id.clone();
        if self.installed_modules.iter().any(|m| m.manifest().id == id) {
            return;
        }
        {
            let mut builder = RuntimeBuilder::new(&mut self.world);
            module.register(&mut builder);
        }
        self.installed_modules.push(module);
    }

    /// Whether `id` was registered into this runtime.
    #[cfg(feature = "agent-module")]
    pub fn has_module(&self, id: &crate::engine::kernel::module::ModuleId) -> bool {
        self.installed_modules
            .iter()
            .any(|m| m.manifest().id == *id)
    }

    /// Measure wall-clock delta, advance the clock, and run one frame.
    pub fn tick(&mut self) {
        let dt = self.world.resource_mut::<EngineTime>().tick();
        self.run_frame(dt);
    }

    /// Run one frame with an explicit delta (deterministic / headless).
    pub fn tick_with_dt(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, MAX_FRAME_DT);
        self.world.resource_mut::<EngineTime>().advance(dt);
        self.run_frame(dt);
    }

    fn run_frame(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, MAX_FRAME_DT);
        // Variable-step phases see the frame delta.
        self.world.insert_resource(FrameTime(dt));

        self.world.run_schedule(FramePhase::Input);
        self.world.run_schedule(FramePhase::PreUpdate);

        let fixed_dt = self.fixed_dt();
        self.fixed_accumulator += dt;
        let mut steps = 0u32;
        while self.fixed_accumulator >= fixed_dt && steps < self.max_fixed_steps_per_frame {
            self.world.insert_resource(FrameTime(fixed_dt));
            self.world.run_schedule(FramePhase::FixedUpdate);
            self.fixed_accumulator -= fixed_dt;
            steps += 1;
        }
        // Drop the leftover backlog once the cap is hit so the sim
        // does not spiral after a long stall.
        if steps == self.max_fixed_steps_per_frame {
            self.fixed_accumulator = 0.0;
        }
        self.world
            .resource_mut::<EngineTime>()
            .fixed_steps_this_frame = steps;

        // Back to the frame delta for Update / PostUpdate / Extract.
        self.world.insert_resource(FrameTime(dt));
        self.world.run_schedule(FramePhase::Update);
        self.world.run_schedule(FramePhase::PostUpdate);
        self.commands.apply(&mut self.world);
        self.world.run_schedule(FramePhase::Extract);

        // Edges (just_pressed / just_released / mouse delta) live for
        // exactly one frame: clear them only after every phase ran.
        self.world.resource_mut::<InputState>().end_frame();
    }

    /// Run the render phase against `target`.
    ///
    /// R1 ships the plumbing only: the phases exist, but the 2D
    /// pipeline that fills this in lands with R2. Calling it now runs
    /// whatever systems are registered in [`FramePhase::Render`].
    pub fn render_to(&mut self, _target: &wgpu::TextureView) {
        self.world.run_schedule(FramePhase::Render);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::input::{Button, InputDelta};
    use winit::keyboard::KeyCode;

    #[derive(Resource, Default)]
    struct PhaseLog(Vec<&'static str>);

    #[test]
    fn phases_run_in_declaration_order() {
        let mut rt = EngineRuntime::new();
        rt.world_mut().insert_resource(PhaseLog::default());
        rt.add_systems(FramePhase::Input, |mut log: ResMut<PhaseLog>| {
            log.0.push("input")
        });
        rt.add_systems(FramePhase::PreUpdate, |mut log: ResMut<PhaseLog>| {
            log.0.push("pre")
        });
        rt.add_systems(FramePhase::FixedUpdate, |mut log: ResMut<PhaseLog>| {
            log.0.push("fixed")
        });
        rt.add_systems(FramePhase::Update, |mut log: ResMut<PhaseLog>| {
            log.0.push("update")
        });
        rt.add_systems(FramePhase::PostUpdate, |mut log: ResMut<PhaseLog>| {
            log.0.push("post")
        });
        rt.add_systems(FramePhase::Extract, |mut log: ResMut<PhaseLog>| {
            log.0.push("extract")
        });

        rt.tick_with_dt(1.0 / 60.0);

        let log = &rt.world().resource::<PhaseLog>().0;
        assert_eq!(*log, ["input", "pre", "fixed", "update", "post", "extract"]);
    }

    #[test]
    fn fixed_update_runs_per_accumulated_step() {
        let mut rt = EngineRuntime::new();
        rt.world_mut().insert_resource(PhaseLog::default());
        rt.add_systems(FramePhase::FixedUpdate, |mut log: ResMut<PhaseLog>| {
            log.0.push("fixed")
        });

        let fixed = rt.fixed_dt();
        rt.tick_with_dt(fixed * 3.0);

        assert_eq!(rt.world().resource::<PhaseLog>().0.len(), 3);
        assert_eq!(rt.time().fixed_steps_this_frame, 3);
    }

    #[test]
    fn fixed_step_backlog_is_capped() {
        let mut rt = EngineRuntime::new();
        rt.set_max_fixed_steps_per_frame(2);
        rt.world_mut().insert_resource(PhaseLog::default());
        rt.add_systems(FramePhase::FixedUpdate, |mut log: ResMut<PhaseLog>| {
            log.0.push("fixed")
        });

        rt.tick_with_dt(1.0);

        assert_eq!(rt.world().resource::<PhaseLog>().0.len(), 2);
    }

    #[test]
    fn commands_apply_after_post_update() {
        let mut rt = EngineRuntime::new();
        let mut queue = CommandQueue::new();
        queue.push(|world: &mut World| world.insert_resource(PhaseLog(vec!["cmd"])));
        std::mem::swap(rt.commands_mut(), &mut queue);

        rt.world_mut().insert_resource(PhaseLog::default());
        rt.add_systems(FramePhase::Extract, |log: Res<PhaseLog>| {
            assert_eq!(log.0, vec!["cmd"]);
        });

        rt.tick_with_dt(1.0 / 60.0);
        assert!(rt.commands_mut().is_empty());
    }

    #[test]
    fn input_edges_survive_until_the_frame_runs() {
        let mut rt = EngineRuntime::new();
        rt.input_mut().apply(InputDelta::KeyPressed(KeyCode::Space));

        rt.world_mut().insert_resource(PhaseLog::default());
        rt.add_systems(FramePhase::Input, |input: Res<InputState>| {
            assert!(input.just_pressed(Button::Key(KeyCode::Space)));
        });

        rt.tick_with_dt(1.0 / 60.0);

        assert!(!rt.input().just_pressed(Button::Key(KeyCode::Space)));
        assert!(rt.input().pressed(Button::Key(KeyCode::Space)));
    }

    #[test]
    fn three_frames_produce_three_clock_ticks() {
        let mut rt = EngineRuntime::new();
        rt.tick_with_dt(0.1);
        rt.tick_with_dt(0.1);
        rt.tick_with_dt(0.1);
        assert_eq!(rt.time().frame_count, 3);
    }
}
