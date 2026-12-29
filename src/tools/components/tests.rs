//! Checks that joins, links and pages of components survive the way into a file and back.

use super::*;
use crate::object::Body;
use crate::object::frame::Frame;
use crate::object::shape::Bind;
use crate::tools::Tool;

/// Two boxes joined by a line, the first leading to the second page and the other to the web.
fn board() -> Canvas {
    let mut c = Canvas::default();
    c.set_tool(Tool::Select);
    c.add_page();
    let other = c.active_page_id() as u64;
    c.select_page(1);
    let mut list = crate::tools::mind_map::drawn(&[("One".into(), 0), ("Two".into(), 0)]);
    let links = [Link::Page(other), Link::Web("https://a.b".into())];
    for object in &mut list {
        let object = Arc::make_mut(object);
        // Plain shapes, not a mind map.
        if let Body::Shape(shape) = &mut object.body {
            shape.mind = None;
            object.link = match shape.words.as_str() {
                "One" => Some(links[0].clone()),
                "Two" => Some(links[1].clone()),
                _ => None,
            };
        }
    }
    c.selection = list.iter().map(|o| o.id).collect();
    c.commit_objects(list);
    c
}

fn binds(all: &[Arc<Object>]) -> Vec<Bind> {
    let own = |o: &Arc<Object>| match &o.body {
        Body::Shape(shape) => shape.binds.into_iter().flatten().collect(),
        _ => Vec::new(),
    };
    all.iter().flat_map(own).collect()
}

#[test]
fn a_component_comes_back_from_its_file_whole() {
    let c = board();
    let kept = gathered(&c).expect("something is selected");
    assert_eq!(kept.pages.len(), 2, "the page it leads to stands beside it");
    let read = mugen_format::decode(&mugen_format::encode(&kept).unwrap()).unwrap();
    let (all, lost) = placed(&c, &read);
    assert!(!lost && all.len() == 3);
    // One group with ids of its own, joined among themselves.
    assert!(all[0].group.is_some() && all.iter().all(|o| o.group == all[0].group));
    let old: Vec<u64> = c.objects().iter().map(|o| o.id).collect();
    assert!(all.iter().all(|o| !old.contains(&o.id)));
    let binds = binds(&all);
    assert_eq!(binds.len(), 2);
    assert!(binds.iter().all(|bind| all.iter().any(|o| o.id == bind.object)));
    let links: Vec<&Link> = all.iter().filter_map(|o| o.link.as_ref()).collect();
    assert!(links.contains(&&Link::Page(c.pages()[1].id as u64)));
    assert!(links.contains(&&Link::Web("https://a.b".into())));
}

#[test]
fn a_board_without_the_page_loses_only_the_link_to_it() {
    let kept = gathered(&board()).unwrap();
    let (all, lost) = placed(&Canvas::default(), &kept);
    assert!(lost);
    let web = all.iter().filter_map(|o| o.link.as_ref());
    assert_eq!(web.collect::<Vec<_>>(), [&Link::Web("https://a.b".into())]);
}

#[test]
fn copies_do_not_touch_what_is_kept() {
    let mut c = board();
    let folder = std::env::temp_dir().join(format!("mugen-stock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    c.stock.room = Some(folder.clone());
    let path = folder.join("1.mugen");
    let part = Part {
        path: path.clone(),
        board: gathered(&c).unwrap(),
    };
    part.write().unwrap();
    c.stock.all.push(part);
    let frames = |part: &Part| -> Vec<Frame> { part.page().objects.iter().map(|o| o.frame).collect() };
    let before = frames(&c.stock.all[0]);
    insert(&mut c, &path, Some([500.0; 2]));
    assert_eq!(c.objects().len(), 6);
    c.undo();
    assert_eq!(c.objects().len(), 3);
    assert_eq!(frames(&c.stock.all[0]), before);

    rename(&mut c, &path, "  Pair ");
    rename(&mut c, &path, " ");
    assert_eq!(find(&folder).0[0].name(), "Pair");
    remove(&mut c, &path);
    assert!(find(&folder).0.is_empty());
    restore(&mut c);
    // One that is damaged stays where it is and is counted.
    std::fs::write(folder.join("0.mugen"), "no board").unwrap();
    let (all, odd) = find(&folder);
    assert_eq!((all.len(), odd), (1, 1));
    std::fs::remove_dir_all(&folder).unwrap();
}
