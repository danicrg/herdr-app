//! `on_size_change` reports sizes in the pixels a script writes, so a size fed
//! back into `.w(...)` fills the element at any zoom.
//!
//! Its own test binary: the zoom is process-wide, and no other test should see
//! it changed.

use std::{cell::RefCell, ops::Deref, rc::Rc};

use gpui::{IntoElement, Render, TestAppContext, VisualTestContext, px, size};
use herdr_shell::{
    HostModule, HostValue, ShellRoot, ShellRuntime, policy::Policy, set_pixel_scale,
};

struct Mounted(gpui::Entity<ShellRoot>);
impl Render for Mounted {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

/// Draws until the deferred size callbacks and the renders they ask for are done.
fn settle(visual: &mut VisualTestContext) {
    for _ in 0..3 {
        visual.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        visual.run_until_parked();
    }
}

#[gpui::test]
fn size_change_reports_script_pixels_at_any_zoom(cx: &mut TestAppContext) {
    cx.update(herdr_shell::init);
    let dir = tempfile::tempdir().unwrap();
    // The outer size sizes the inner bar; the bar must report the same width.
    std::fs::write(dir.path().join("main.js"), r#"
import { View, div } from "gpui-kit";
import { note } from "fixture";
export default class extends View {
  render() {
    return div().id("root").size_full()
      .on_size_change((size, cx) => { this.width = size.width; note("root", size.width, size.height); cx.notify(); })
      .child(div().id("bar").w(this.width ?? 10).h(4)
        .on_size_change((size) => note("bar", size.width, size.height)));
  }
}"#).unwrap();
    let notes = Rc::new(RefCell::new(Vec::new()));
    let calls = notes.clone();
    herdr_shell::policy::set_default(
        Policy::new()
            .with_host_module(HostModule::new("fixture").function("note", move |a| {
                calls
                    .borrow_mut()
                    .push((a.string(0)?.to_owned(), a.number(1)?, a.number(2)?));
                Ok(HostValue::Null)
            }))
            .unwrap(),
    );

    set_pixel_scale(1.25);
    let runtime = ShellRuntime::new_isolated().unwrap();
    let window =
        cx.add_window(|window, cx| Mounted(runtime.try_load(dir.path(), window, cx).unwrap()));
    let mut visual = VisualTestContext::from_window(*window.deref(), cx);
    visual.simulate_resize(size(px(720.), px(480.)));
    let last = |name: &str| {
        notes
            .borrow()
            .iter()
            .rev()
            .find(|n| n.0 == name)
            .map(|n| (n.1, n.2))
    };

    settle(&mut visual);
    assert_eq!(
        last("root"),
        Some((576., 384.)),
        "720 x 480 window px at zoom 1.25"
    );
    assert_eq!(
        last("bar"),
        Some((576., 4.)),
        "a bar written at the reported width fills the root"
    );

    // The window keeps its size; only the zoom changes, and the size is reported anew.
    set_pixel_scale(1.);
    settle(&mut visual);
    assert_eq!(last("root"), Some((720., 480.)));
    assert_eq!(last("bar"), Some((720., 4.)));

    visual.update(|window, _| window.remove_window());
    visual.run_until_parked();
}
