//! E1.6 — Inspector panel for the selected entity.
//!
//! Components derive `bevy_reflect::Reflect` (behind the `editor`
//! feature) so type metadata is available to future generic tooling.
//! Fields backed by types bevy_reflect does not know about in this
//! workspace (glam 0.33 vs the 0.32 bundled with bevy_reflect) are
//! marked `#[reflect(ignore)]`; those are edited through the typed
//! setters below instead.

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use egui::Ui;
use glam::{Quat, Vec2, Vec3};
use serde_json::{json, Value};

use crate::engine::ecs::components::{
    AabbComponent, AccelerationComponent, EquipmentComponent, LifetimeComponent, NameComponent,
    Pool, SkillComponent, SpriteComponent, VelocityComponent,
};
use crate::engine::ecs::TransformComponent;
use crate::engine::editor::chrome::hierarchy::entity_label;
use crate::engine::editor::selection::SelectionResource;

/// Stateless helpers used by the inspector panel and agent tools (E1.10).
pub struct InspectorState;

impl InspectorState {
    /// Fully-qualified names of every component on `entity`, sorted.
    pub fn component_types(world: &World, entity: Entity) -> Vec<String> {
        let Ok(entity_ref) = world.get_entity(entity) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entity_ref
            .archetype()
            .components()
            .iter()
            .filter_map(|id| world.components().get_info(*id))
            .map(|info| info.name().to_string())
            .collect();
        names.sort();
        names
    }

    /// Assign `field` of component `type_name` from a JSON value.
    ///
    /// Accepts either the short (`TransformComponent`) or fully
    /// qualified type name. Returns a human-readable error for unknown
    /// components / fields or JSON values of the wrong shape.
    pub fn set_field(
        world: &mut World,
        entity: Entity,
        type_name: &str,
        field: &str,
        value: Value,
    ) -> Result<(), String> {
        let missing = || format!("entity {entity:?} has no {type_name}");
        match short_type_name(type_name) {
            "TransformComponent" => {
                let mut c = world
                    .get_mut::<TransformComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "translation" => c.translation = value_vec3(&value)?,
                    "scale" => c.scale = value_vec3(&value)?,
                    "rotation" => c.rotation = value_quat(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "VelocityComponent" => {
                let mut c = world
                    .get_mut::<VelocityComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "0" | "velocity" => c.0 = value_vec3(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "AccelerationComponent" => {
                let mut c = world
                    .get_mut::<AccelerationComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "0" | "acceleration" => c.0 = value_vec3(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "AabbComponent" => {
                let mut c = world.get_mut::<AabbComponent>(entity).ok_or_else(missing)?;
                match field {
                    "min" => c.min = value_vec3(&value)?,
                    "max" => c.max = value_vec3(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "LifetimeComponent" => {
                let mut c = world
                    .get_mut::<LifetimeComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "remaining" => c.remaining = value_f32(&value)?,
                    "total" => c.total = value_f32(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "NameComponent" => {
                let mut c = world.get_mut::<NameComponent>(entity).ok_or_else(missing)?;
                match field {
                    "0" | "name" => c.0 = value_string(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "Pool" => {
                let mut c = world.get_mut::<Pool>(entity).ok_or_else(missing)?;
                match field {
                    "current" => c.current = value_f32(&value)?,
                    "max" => c.max = value_f32(&value)?,
                    "regen_per_sec" => c.regen_per_sec = value_f32(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "SkillComponent" => {
                let mut c = world
                    .get_mut::<SkillComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "id" => c.id = value_string(&value)?,
                    "cooldown_remaining" => c.cooldown_remaining = value_f32(&value)?,
                    "max_cooldown" => c.max_cooldown = value_f32(&value)?,
                    other => return Err(unknown_field(type_name, other)),
                }
            }
            "SpriteComponent" => {
                let mut c = world
                    .get_mut::<SpriteComponent>(entity)
                    .ok_or_else(missing)?;
                match &mut *c {
                    SpriteComponent::Solid {
                        position,
                        size,
                        color,
                        z_order,
                    }
                    | SpriteComponent::Textured {
                        position,
                        size,
                        color,
                        z_order,
                        ..
                    } => match field {
                        "position" => *position = value_vec2(&value)?,
                        "size" => *size = value_vec2(&value)?,
                        "color" => *color = value_color(&value)?,
                        "z_order" => *z_order = value_f32(&value)?,
                        other => return Err(unknown_field(type_name, other)),
                    },
                }
            }
            "EquipmentComponent" => {
                return Err("EquipmentComponent slots are read-only in the inspector".into());
            }
            other => return Err(format!("unknown component type {other}")),
        }
        Ok(())
    }

    /// Read `field` of component `type_name` as JSON (used by
    /// `SetFieldCommand` to capture the pre-edit value).
    pub fn get_field(
        world: &World,
        entity: Entity,
        type_name: &str,
        field: &str,
    ) -> Result<Value, String> {
        let missing = || format!("entity {entity:?} has no {type_name}");
        match short_type_name(type_name) {
            "TransformComponent" => {
                let c = world
                    .get::<TransformComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "translation" => Ok(json_vec3(c.translation)),
                    "scale" => Ok(json_vec3(c.scale)),
                    "rotation" => Ok(json!([
                        c.rotation.x,
                        c.rotation.y,
                        c.rotation.z,
                        c.rotation.w
                    ])),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "VelocityComponent" => {
                let c = world.get::<VelocityComponent>(entity).ok_or_else(missing)?;
                match field {
                    "0" | "velocity" => Ok(json_vec3(c.0)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "AccelerationComponent" => {
                let c = world
                    .get::<AccelerationComponent>(entity)
                    .ok_or_else(missing)?;
                match field {
                    "0" | "acceleration" => Ok(json_vec3(c.0)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "AabbComponent" => {
                let c = world.get::<AabbComponent>(entity).ok_or_else(missing)?;
                match field {
                    "min" => Ok(json_vec3(c.min)),
                    "max" => Ok(json_vec3(c.max)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "LifetimeComponent" => {
                let c = world.get::<LifetimeComponent>(entity).ok_or_else(missing)?;
                match field {
                    "remaining" => Ok(json!(c.remaining)),
                    "total" => Ok(json!(c.total)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "NameComponent" => {
                let c = world.get::<NameComponent>(entity).ok_or_else(missing)?;
                match field {
                    "0" | "name" => Ok(json!(c.0)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "Pool" => {
                let c = world.get::<Pool>(entity).ok_or_else(missing)?;
                match field {
                    "current" => Ok(json!(c.current)),
                    "max" => Ok(json!(c.max)),
                    "regen_per_sec" => Ok(json!(c.regen_per_sec)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "SkillComponent" => {
                let c = world.get::<SkillComponent>(entity).ok_or_else(missing)?;
                match field {
                    "id" => Ok(json!(c.id)),
                    "cooldown_remaining" => Ok(json!(c.cooldown_remaining)),
                    "max_cooldown" => Ok(json!(c.max_cooldown)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "SpriteComponent" => {
                let c = world.get::<SpriteComponent>(entity).ok_or_else(missing)?;
                let (position, size, color, z_order) = match c {
                    SpriteComponent::Solid {
                        position,
                        size,
                        color,
                        z_order,
                    }
                    | SpriteComponent::Textured {
                        position,
                        size,
                        color,
                        z_order,
                        ..
                    } => (*position, *size, *color, *z_order),
                };
                match field {
                    "position" => Ok(json_vec2(position)),
                    "size" => Ok(json_vec2(size)),
                    "color" => Ok(json!(color)),
                    "z_order" => Ok(json!(z_order)),
                    other => Err(unknown_field(type_name, other)),
                }
            }
            "EquipmentComponent" => {
                Err("EquipmentComponent slots are read-only in the inspector".into())
            }
            other => Err(format!("unknown component type {other}")),
        }
    }

    /// Register the inspector-editable components with a reflect type
    /// registry. `StateMachine<S>` is generic and is registered by the
    /// user side for its concrete state type.
    pub fn register_types(registry: &mut bevy_reflect::TypeRegistry) {
        registry.register::<NameComponent>();
        registry.register::<TransformComponent>();
        registry.register::<VelocityComponent>();
        registry.register::<AccelerationComponent>();
        registry.register::<AabbComponent>();
        registry.register::<LifetimeComponent>();
        registry.register::<Pool>();
        registry.register::<SkillComponent>();
        registry.register::<EquipmentComponent>();
        registry.register::<SpriteComponent>();
    }
}

/// Render the inspector for the current selection.
pub fn render_inspector(ui: &mut Ui, world: &mut World, selection: &mut SelectionResource) {
    let Some(entity) = selection.selected() else {
        ui.label("Select an entity in the Hierarchy.");
        return;
    };
    if world.get_entity(entity).is_err() {
        ui.label("Selected entity no longer exists.");
        selection.select(None);
        return;
    }

    ui.label(format!("Entity {}", entity_label(world, entity)));
    ui.separator();

    let types = InspectorState::component_types(world, entity);
    if types.is_empty() {
        ui.label("No components.");
        return;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for type_name in &types {
                let short = short_type_name(type_name);
                let default_open = matches!(
                    short,
                    "TransformComponent" | "SpriteComponent" | "NameComponent"
                );
                egui::CollapsingHeader::new(short)
                    .default_open(default_open)
                    .show(ui, |ui| inspector_fields(ui, world, entity, short));
            }
        });
}

fn inspector_fields(ui: &mut Ui, world: &mut World, entity: Entity, short: &str) {
    match short {
        "NameComponent" => {
            if let Some(mut c) = world.get_mut::<NameComponent>(entity) {
                ui.text_edit_singleline(&mut c.0);
            }
        }
        "TransformComponent" => {
            if let Some(mut c) = world.get_mut::<TransformComponent>(entity) {
                edit_vec3(ui, "translation", &mut c.translation);
                edit_vec3(ui, "scale", &mut c.scale);
                let (x, y, z) = c.rotation.to_euler(glam::EulerRot::XYZ);
                ui.label(format!(
                    "rotation {:.1}°, {:.1}°, {:.1}°",
                    x.to_degrees(),
                    y.to_degrees(),
                    z.to_degrees()
                ));
            }
        }
        "VelocityComponent" => {
            if let Some(mut c) = world.get_mut::<VelocityComponent>(entity) {
                edit_vec3(ui, "velocity", &mut c.0);
            }
        }
        "AccelerationComponent" => {
            if let Some(mut c) = world.get_mut::<AccelerationComponent>(entity) {
                edit_vec3(ui, "acceleration", &mut c.0);
            }
        }
        "AabbComponent" => {
            if let Some(mut c) = world.get_mut::<AabbComponent>(entity) {
                edit_vec3(ui, "min", &mut c.min);
                edit_vec3(ui, "max", &mut c.max);
            }
        }
        "LifetimeComponent" => {
            if let Some(mut c) = world.get_mut::<LifetimeComponent>(entity) {
                edit_scalar(ui, "remaining", &mut c.remaining);
                edit_scalar(ui, "total", &mut c.total);
            }
        }
        "Pool" => {
            if let Some(mut c) = world.get_mut::<Pool>(entity) {
                edit_scalar(ui, "current", &mut c.current);
                edit_scalar(ui, "max", &mut c.max);
                edit_scalar(ui, "regen_per_sec", &mut c.regen_per_sec);
            }
        }
        "SkillComponent" => {
            if let Some(mut c) = world.get_mut::<SkillComponent>(entity) {
                ui.horizontal(|ui| {
                    ui.label("id");
                    ui.text_edit_singleline(&mut c.id);
                });
                edit_scalar(ui, "cooldown_remaining", &mut c.cooldown_remaining);
                edit_scalar(ui, "max_cooldown", &mut c.max_cooldown);
            }
        }
        "SpriteComponent" => {
            if let Some(mut c) = world.get_mut::<SpriteComponent>(entity) {
                match &mut *c {
                    SpriteComponent::Solid {
                        position,
                        size,
                        color,
                        z_order,
                    }
                    | SpriteComponent::Textured {
                        position,
                        size,
                        color,
                        z_order,
                        ..
                    } => {
                        edit_vec2(ui, "position", position);
                        edit_vec2(ui, "size", size);
                        edit_color(ui, color);
                        edit_scalar(ui, "z_order", z_order);
                    }
                }
            }
        }
        "EquipmentComponent" => {
            if let Some(c) = world.get::<EquipmentComponent>(entity) {
                ui.label(format!("{} slot(s)", c.slots.len()));
            }
        }
        _ => {
            ui.label("Read-only component.");
        }
    }
}

fn edit_scalar(ui: &mut Ui, label: &str, value: &mut f32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(value).speed(0.01));
    });
}

fn edit_vec2(ui: &mut Ui, label: &str, value: &mut Vec2) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(&mut value.x).speed(0.01));
        ui.add(egui::DragValue::new(&mut value.y).speed(0.01));
    });
}

fn edit_vec3(ui: &mut Ui, label: &str, value: &mut Vec3) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(&mut value.x).speed(0.01));
        ui.add(egui::DragValue::new(&mut value.y).speed(0.01));
        ui.add(egui::DragValue::new(&mut value.z).speed(0.01));
    });
}

fn edit_color(ui: &mut Ui, color: &mut [f32; 4]) {
    ui.horizontal(|ui| {
        ui.label("color");
        for channel in color.iter_mut() {
            ui.add(egui::DragValue::new(channel).speed(0.005).range(0.0..=1.0));
        }
    });
}

fn short_type_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn unknown_field(type_name: &str, field: &str) -> String {
    format!("{type_name} has no editable field {field}")
}

fn json_vec2(value: Vec2) -> Value {
    json!([value.x, value.y])
}

fn json_vec3(value: Vec3) -> Value {
    json!([value.x, value.y, value.z])
}

fn value_f32(value: &Value) -> Result<f32, String> {
    value
        .as_f64()
        .map(|v| v as f32)
        .ok_or_else(|| format!("expected a number, got {value}"))
}

fn value_string(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("expected a string, got {value}"))
}

fn value_vec2(value: &Value) -> Result<Vec2, String> {
    let arr = value
        .as_array()
        .ok_or_else(|| format!("expected [x, y], got {value}"))?;
    if arr.len() != 2 {
        return Err(format!("expected [x, y], got {value}"));
    }
    Ok(Vec2::new(value_f32(&arr[0])?, value_f32(&arr[1])?))
}

fn value_vec3(value: &Value) -> Result<Vec3, String> {
    let arr = value
        .as_array()
        .ok_or_else(|| format!("expected [x, y, z], got {value}"))?;
    if arr.len() != 3 {
        return Err(format!("expected [x, y, z], got {value}"));
    }
    Ok(Vec3::new(
        value_f32(&arr[0])?,
        value_f32(&arr[1])?,
        value_f32(&arr[2])?,
    ))
}

fn value_quat(value: &Value) -> Result<Quat, String> {
    let arr = value
        .as_array()
        .ok_or_else(|| format!("expected [x, y, z, w], got {value}"))?;
    if arr.len() != 4 {
        return Err(format!("expected [x, y, z, w], got {value}"));
    }
    Ok(Quat::from_xyzw(
        value_f32(&arr[0])?,
        value_f32(&arr[1])?,
        value_f32(&arr[2])?,
        value_f32(&arr[3])?,
    ))
}

fn value_color(value: &Value) -> Result<[f32; 4], String> {
    let arr = value
        .as_array()
        .ok_or_else(|| format!("expected [r, g, b] or [r, g, b, a], got {value}"))?;
    if arr.len() != 3 && arr.len() != 4 {
        return Err(format!("expected [r, g, b] or [r, g, b, a], got {value}"));
    }
    let r = value_f32(&arr[0])?;
    let g = value_f32(&arr[1])?;
    let b = value_f32(&arr[2])?;
    let a = if arr.len() == 4 {
        value_f32(&arr[3])?
    } else {
        1.0
    };
    Ok([r, g, b, a])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inspector_lists_components_for_entity() {
        let mut world = World::new();
        let e = world.spawn(TransformComponent::default()).id();
        let types = InspectorState::component_types(&world, e);
        assert!(
            types.iter().any(|n| n.contains("Transform")),
            "component types: {types:?}"
        );
    }

    #[test]
    fn inspector_edits_transform_translation() {
        let mut world = World::new();
        let e = world.spawn(TransformComponent::default()).id();
        InspectorState::set_field(
            &mut world,
            e,
            "TransformComponent",
            "translation",
            json!([1.0, 2.0, 0.0]),
        )
        .unwrap();
        let t = world.get::<TransformComponent>(e).unwrap();
        assert_eq!(t.translation, Vec3::new(1.0, 2.0, 0.0));
    }

    #[test]
    fn inspector_edits_velocity_and_acceleration() {
        let mut world = World::new();
        let e = world
            .spawn((
                VelocityComponent::default(),
                AccelerationComponent::default(),
            ))
            .id();
        InspectorState::set_field(
            &mut world,
            e,
            "VelocityComponent",
            "0",
            json!([3.0, -1.0, 0.0]),
        )
        .unwrap();
        InspectorState::set_field(
            &mut world,
            e,
            "AccelerationComponent",
            "acceleration",
            json!([0.0, 9.8, 0.0]),
        )
        .unwrap();
        assert_eq!(
            world.get::<VelocityComponent>(e).unwrap().0,
            Vec3::new(3.0, -1.0, 0.0)
        );
        assert_eq!(
            world.get::<AccelerationComponent>(e).unwrap().0,
            Vec3::new(0.0, 9.8, 0.0)
        );
    }

    #[test]
    fn inspector_edits_name_and_lifetime() {
        let mut world = World::new();
        let e = world
            .spawn((
                NameComponent("hero".into()),
                LifetimeComponent {
                    remaining: 5.0,
                    total: 5.0,
                },
            ))
            .id();
        InspectorState::set_field(&mut world, e, "NameComponent", "0", json!("villain")).unwrap();
        InspectorState::set_field(&mut world, e, "LifetimeComponent", "remaining", json!(2.5))
            .unwrap();
        assert_eq!(world.get::<NameComponent>(e).unwrap().0, "villain");
        assert_eq!(world.get::<LifetimeComponent>(e).unwrap().remaining, 2.5);
    }

    #[test]
    fn inspector_edits_sprite_fields() {
        let mut world = World::new();
        let e = world.spawn(SpriteComponent::default()).id();
        InspectorState::set_field(
            &mut world,
            e,
            "SpriteComponent",
            "position",
            json!([4.0, 5.0]),
        )
        .unwrap();
        InspectorState::set_field(
            &mut world,
            e,
            "SpriteComponent",
            "color",
            json!([0.1, 0.2, 0.3]),
        )
        .unwrap();
        let sprite = world.get::<SpriteComponent>(e).unwrap();
        assert_eq!(sprite.position(), Vec2::new(4.0, 5.0));
        match sprite {
            SpriteComponent::Solid { color, .. } => assert_eq!(*color, [0.1, 0.2, 0.3, 1.0]),
            _ => panic!("expected solid"),
        }
    }

    #[test]
    fn inspector_rejects_unknown_field() {
        let mut world = World::new();
        let e = world.spawn(TransformComponent::default()).id();
        let err =
            InspectorState::set_field(&mut world, e, "TransformComponent", "nope", json!(1.0))
                .unwrap_err();
        assert!(err.contains("nope"));
    }

    #[test]
    fn inspector_registers_component_types() {
        let mut registry = bevy_reflect::TypeRegistry::new();
        InspectorState::register_types(&mut registry);
        assert!(registry
            .get(std::any::TypeId::of::<TransformComponent>())
            .is_some());
        assert!(registry
            .get(std::any::TypeId::of::<SpriteComponent>())
            .is_some());
    }
}
