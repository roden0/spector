//! What the studio says, in the languages of the engine.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    pub game_title: String,
    pub game_author: String,
    pub game_author_hint: String,

    pub scenes: String,
    pub objects: String,
    pub errors: String,
    pub warnings: String,
    pub first_scene: String,
    pub new_scene: String,
    pub to_create: String,
    pub to_write: String,
    pub no_description: String,

    pub scene: String,
    pub object: String,
    pub step: String,
    pub scene_title: String,
    pub scene_title_hint: String,
    pub scene_text: String,
    pub scene_text_hint: String,
    pub scene_image: String,
    pub scene_image_hint: String,
    pub own_image: String,
    pub image_found: String,
    pub image_missing: String,
    pub look_again: String,
    pub scene_objects: String,
    pub scene_objects_hint: String,
    pub new_object: String,
    pub known_object: String,
    pub which_object: String,
    pub scene_exits: String,
    pub scene_exits_hint: String,
    pub new_exit: String,
    pub conditional: String,
    pub which_direction: String,
    pub which_target: String,
    pub to_new_scene: String,
    pub remove_exit: String,
    pub new_scene_title: String,
    pub way_back: String,
    pub yes: String,
    pub no: String,

    pub object_name: String,
    pub object_name_hint: String,
    pub object_aliases: String,
    pub object_aliases_hint: String,
    pub object_text: String,
    pub object_text_hint: String,
    pub object_verbs: String,
    pub object_verbs_hint: String,
    pub other_verb: String,
    pub by_hand: String,
    pub which_verb: String,
    pub which_verb_hint: String,
    pub verb_text: String,
    pub verb_text_hint: String,
    pub object_carry: String,
    pub carry_no: String,
    pub carry_yes: String,
    pub carry_wear: String,
    pub object_in_scene: String,
    pub object_in_scene_hint: String,

    pub summary: String,
    pub test_scene: String,
    pub title: String,
    pub text: String,
    pub image: String,
    pub exits: String,
    pub name: String,
    pub aliases: String,
    pub verbs: String,
    pub carry: String,
    pub in_scene: String,
    pub next_to_write: String,
    pub remove_object: String,
    pub go_home: String,
    pub back: String,
    pub go_on: String,
    pub empty: String,

    pub keys_menu: String,
    pub keys_home: String,
    pub keys_short: String,
    pub keys_long: String,

    pub is_required: String,
    pub changed_outside: String,
    pub no_sections: String,
    pub not_a_verb: String,
    pub cannot_test: String,
    pub cannot_edit: String,
    pub has_section: String,
    pub cannot_save: String,
    pub press_again: String,
    pub bye: String,
}

impl Texts {
    /// In the language of the game, or in English if the studio does not speak it.
    pub fn new(language: &str) -> Self {
        let source = match language {
            "es" => include_str!("locales/es.json"),
            _ => include_str!("locales/en.json"),
        };
        serde_json::from_str(source).expect("the texts of the studio are complete")
    }
}

/// Replaces each `{key}` with its value.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |text, (key, value)| {
            text.replace(&format!("{{{key}}}"), value)
        })
}
