//! Persona: identity + backstory for an Agent.

use smallvec::SmallVec;
use bevy_ecs::prelude::*;

#[derive(Component, Debug, Clone)]
pub struct Persona {
    pub name: String,
    pub backstory: String,
    pub traits: SmallVec<[String; 8]>,
    pub system_prompt: String,
}

impl Default for Persona {
    fn default() -> Self {
        Self {
            name: "agent".into(),
            backstory: String::new(),
            traits: SmallVec::new(),
            system_prompt: "You are a helpful agent.".into(),
        }
    }
}

impl Persona {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }
    pub fn with_backstory(mut self, s: impl Into<String>) -> Self {
        self.backstory = s.into();
        self
    }
    pub fn with_system_prompt(mut self, s: impl Into<String>) -> Self {
        self.system_prompt = s.into();
        self
    }
    pub fn add_trait(mut self, t: impl Into<String>) -> Self {
        self.traits.push(t.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_chains() {
        let p = Persona::new("guide")
            .with_backstory("An old wanderer.")
            .with_system_prompt("Speak in riddles.")
            .add_trait("wise")
            .add_trait("cryptic");
        assert_eq!(p.name, "guide");
        assert_eq!(p.traits.len(), 2);
        assert!(p.system_prompt.contains("riddles"));
    }
}
