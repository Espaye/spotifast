import sys
p = sys.argv[1]
s = open(p, encoding="utf-8", newline="").read()
nl = "\r\n" if "\r\n" in s else "\n"
start = s.index("fn the_windows_taskbar_setting_keeps_its_choice_without_closing_settings()")
end = s.index("assert!(!app.settings.winamp_show_taskbar);", start)
body = s[start:end]
old = 'let control = accessible_node(&tree, "Show the mini player in taskbar", Role::CheckBox);' + nl + "        accessible_frame("
assert body.count(old) == 1, body
body = body.replace(old, old.replace("        accessible_frame(", "        let passes = ctx.cumulative_pass_nr();" + nl + "        let after = accessible_frame("))
diag = """if app.settings.winamp_show_taskbar {
            let names = |tree: &egui::accesskit::TreeUpdate| {
                tree.nodes
                    .iter()
                    .map(|(id, node)| {
                        format!("{id:?} {:?} {:?} off={}", node.role(), node.label(), node.is_disabled())
                    })
                    .collect::<std::collections::BTreeSet<String>>()
            };
            let (old, new) = (names(&tree), names(&after));
            eprintln!();
            eprintln!("DIAG control {control:?} passes {}", ctx.cumulative_pass_nr() - passes);
            for line in old.iter().filter(|line| line.contains("in taskbar")) {
                eprintln!("DIAG before {line}");
            }
            for line in new.iter().filter(|line| line.contains("in taskbar")) {
                eprintln!("DIAG after {line}");
            }
            for line in old.difference(&new).take(25) {
                eprintln!("DIAG gone {line}");
            }
            for line in new.difference(&old).take(25) {
                eprintln!("DIAG new {line}");
            }
        }
        """.replace("\n", nl)
s = s[:start] + body + diag + s[end:]
open(p, "w", encoding="utf-8", newline="").write(s)
