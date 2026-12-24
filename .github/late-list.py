import sys
mode, demo, settings = sys.argv[1:4]
def edit(p, old, new):
    s = open(p, encoding="utf-8", newline="").read()
    nl = "\r\n" if "\r\n" in s else "\n"
    old, new = old.replace("\n", nl), new.replace("\n", nl)
    assert s.count(old) == 1, (p, s.count(old))
    open(p, "w", encoding="utf-8", newline="").write(s.replace(old, new))
if mode == "test":
    edit(demo, """    #[test]
    fn the_windows_taskbar_setting_keeps_its_choice_without_closing_settings() {
""", """    #[test]
    fn a_late_skin_list_and_the_taskbar_switch() {
        use egui::accesskit::Role;
        let (ctx, mut app) = accessible_app("winamp-taskbar-late");
        app.open(Page::Settings);
        app.demo_windows_controls = true;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !app.winamp.choices_known() {
            assert!(std::time::Instant::now() < deadline, "no listing");
            accessible_frame(&ctx, &mut app, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let listed = std::mem::take(&mut app.winamp.choices);
        assert!(!listed.is_empty());
        for _ in 0..4 {
            accessible_frame(&ctx, &mut app, vec![]);
        }
        let tree = accessible_frame(&ctx, &mut app, vec![]);
        let control = accessible_node(&tree, "Show the mini player in taskbar", Role::CheckBox);
        app.winamp.choices = listed;
        let after = accessible_frame(
            &ctx,
            &mut app,
            vec![accessible_action(control, egui::accesskit::Action::Click, None)],
        );
        let moved = accessible_node(&after, "Show the mini player in taskbar", Role::CheckBox);
        println!("PROOF id moved: {} click lost: {}", moved != control, app.settings.winamp_show_taskbar);
        app.backend.shutdown();
    }

    #[test]
    fn the_windows_taskbar_setting_keeps_its_choice_without_closing_settings() {
""")
else:
    edit(settings, """    ui.add_space(6.0);
    add_contents(ui);
    ui.add_space(14.0);
""", """    ui.add_space(6.0);
    ui.push_id(title, add_contents);
    ui.add_space(14.0);
""")
