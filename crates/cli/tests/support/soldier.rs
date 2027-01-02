//! A soldier in the game's own equipment, for the renderer and for the reference.

use openwarband::scene::Person;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn soldier(action: &str) -> Person {
    let items = [
        "itm_mail_hauberk",
        "itm_mail_chausses",
        "itm_leather_gloves",
        "itm_nordic_huscarl_helmet",
        // Without a sheath, which would hang from his belt and is not known to the reference.
        "itm_falchion",
        "itm_plate_covered_round_shield",
    ];
    Person {
        skin: "man".into(),
        items: items.map(String::from).into(),
        action: action.into(),
        ..Default::default()
    }
}

/// The meshes of that soldier for the reference, with the bones that carry them.
pub fn parts() -> Value {
    let part = |mesh: &str, bone: Option<&str>| json!({ "mesh": mesh, "bone": bone });
    json!([
        part("hauberk_a_new", None),
        part("mail_chausses_a", None),
        part("leather_gloves_L", Some("hand.L")),
        part("leather_gloves_R", Some("hand.R")),
        part("Helmet_C_vs2", Some("head")),
        { "mesh": "male_head", "bone": "head", "mirror": true },
        part("falchion_new", Some("item.R")),
        part("shield_round_e", Some("forearm.L")),
    ])
}

/// A folder for files that the reference reads.
pub fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
