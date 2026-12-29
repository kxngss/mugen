//! Checks tool settings: their tables, presets, storage and how they reach objects.

use rune::prefs::Prefs;
use super::tool_options::Tools;
use super::presets::Preset;
use super::presets::built_in;
use super::kept_settings::Kit;
use super::*;
use std::collections::HashSet;

#[test]
fn every_setting_has_its_own_id_and_takes_its_own_value() {
    let mut ids = HashSet::new();
    for tool in Tool::ALL {
        assert_eq!(tool.has_settings(), !fields(tool).is_empty());
        for field in fields(tool) {
            assert!(ids.insert(field.id), "{} twice", field.id);
            let mut tools = Tools::default();
            let value = (field.get)(&tools);
            assert_eq!(
                Value::load(&value.save()),
                Some(value.clone()),
                "{}",
                field.id
            );
            let other = match field.control {
                Control::Slider { min, max, .. } => {
                    Value::Num(if value == Value::Num(max) { min } else { max })
                }
                Control::Toggle | Control::Mark => Value::Flag(value != Value::Flag(true)),
                Control::Choice(names) | Control::Tiles(names) => {
                    assert!(names.len() > 1);
                    Value::Pick(usize::from(value == Value::Pick(0)))
                }
                Control::Color => Value::Color(Some(0x123456)),
                Control::Font | Control::Text(_) | Control::Lines(_) => {
                    Value::Text("Arial".into())
                }
                Control::Shapes => Value::Text("star".into()),
                Control::Actions => continue,
            };
            // A parameter only takes while its shape has it.
            if let Some(entry) = shape::CATALOG.iter().find(|e| {
                tools.shapes.kind = e.id.into();
                (field.shown)(&tools)
            }) {
                tools.shapes.kind = entry.id.into();
            }
            field.put(&mut tools, &other);
            assert_eq!((field.get)(&tools), other, "{}", field.id);
        }
    }
}

#[test]
fn settings_and_presets_are_kept() {
    crate::app::features::on_and_off::only(crate::app::features::Part::ALL);
    let mut prefs = Prefs::memory();
    let mut kit = Kit::read(&prefs);
    kit.now.ink.size = 12.0;
    kit.now.shapes.kind = "star".into();
    kit.now.shapes.set_param(shape::Param::Points, 9.0);
    kit.used("star");
    kit.favor("heart");
    for font in ["Arial", "Georgia", "Arial"] {
        kit.used_font(font);
    }
    kit.presets.push(Preset {
        tool: Tool::Pencil,
        name: "Mine".into(),
        values: vec![("ink.size".into(), "n7".into())],
    });
    kit.touch();
    kit.save(&mut prefs);
    let again = Kit::read(&prefs);
    assert_eq!(again.now, kit.now);
    assert_eq!(
        (&again.presets, &again.recent, &again.favorites),
        (&kit.presets, &kit.recent, &kit.favorites)
    );
    assert_eq!(
        again.presets_of(Tool::Pencil).last().unwrap().0.name,
        "Mine"
    );
    assert_eq!(again.recent_fonts, ["Arial", "Georgia"]);
}

#[test]
fn the_pencil_looks_like_the_preset_that_was_picked() {
    let mut c = Canvas::default();
    assert_eq!(c.kit.pen, "Pencil");
    let pick = |c: &mut Canvas, name: &str| {
        let all = c.kit.presets_of(Tool::Pencil);
        let preset = all.into_iter().find(|(p, _)| p.name == name).unwrap().0;
        c.use_preset(&preset);
    };
    pick(&mut c, "Highlighter");
    assert_eq!(c.kit.pen, "Highlighter");
    // Settings changed by hand do not make it something else.
    let size = field("ink.size").unwrap();
    c.set_tool_value(size, &Value::Num(3.0));
    c.reset_field(field("ink.blend").unwrap());
    assert_eq!(c.kit.pen, "Highlighter");
    // A preset of one's own stays what it was made from.
    assert!(c.save_preset(Tool::Pencil, "Mine"));
    pick(&mut c, "Chalk");
    assert_eq!(c.kit.pen, "Chalk");
    pick(&mut c, "Mine");
    assert_eq!(c.kit.pen, "Highlighter");
    assert_eq!(c.kit.now.ink.size, 3.0);
    assert_eq!(Kit::read(c.presets.prefs()).pen, "Highlighter");
}

#[test]
fn built_in_presets_only_name_settings_there_are() {
    for tool in Tool::ALL {
        for preset in built_in(tool) {
            for (id, value) in &preset.values {
                let field = fields(tool).iter().find(|f| f.id == id);
                let mut tools = Tools::default();
                let value = Value::load(value).unwrap();
                field
                    .unwrap_or_else(|| panic!("{id}"))
                    .put(&mut tools, &value);
                assert_eq!((field.unwrap().get)(&tools), value, "{} {id}", preset.name);
            }
        }
    }
}
