//! Deferred world mutations queued during a frame.
//!
//! R1 only needs the queue itself: the agent / editor command stack
//! (D4) will translate tools into entries here. Commands are applied
//! after `PostUpdate` and before `Extract` so the render phase always
//! sees the final state of the frame.

use bevy_ecs::world::World;

type BoxedCommand = Box<dyn FnOnce(&mut World) + 'static>;

/// FIFO of deferred world mutations.
#[derive(Default)]
pub struct CommandQueue {
    queue: Vec<BoxedCommand>,
}

impl CommandQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a mutation. It runs on the next [`CommandQueue::apply`].
    pub fn push(&mut self, command: impl FnOnce(&mut World) + 'static) {
        self.queue.push(Box::new(command));
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Drain and apply every queued command in FIFO order.
    pub fn apply(&mut self, world: &mut World) {
        for command in self.queue.drain(..) {
            command(world);
        }
    }

    /// Drop queued commands without applying them (e.g. on shutdown).
    pub fn clear(&mut self) {
        self.queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::Resource;

    #[derive(Resource, Default)]
    struct Counter(Vec<u32>);

    #[test]
    fn commands_apply_in_fifo_order() {
        let mut world = World::new();
        world.insert_resource(Counter::default());
        let mut queue = CommandQueue::new();
        queue.push(|w: &mut World| w.resource_mut::<Counter>().0.push(1));
        queue.push(|w: &mut World| w.resource_mut::<Counter>().0.push(2));
        assert_eq!(queue.len(), 2);

        queue.apply(&mut world);
        assert!(queue.is_empty());
        assert_eq!(world.resource::<Counter>().0, vec![1, 2]);
    }
}
