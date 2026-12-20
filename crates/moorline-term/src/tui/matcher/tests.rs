use super::*;

#[test]
fn wrappers_and_directories_fall_away() {
    assert_eq!(program_line("sudo nano /etc/hosts"), "nano /etc/hosts");
    assert_eq!(program_line("sudo -u root -E vim x"), "vim x");
    assert_eq!(program_line("sudo --user root htop"), "htop");
    assert_eq!(
        program_line("LANG=C env TERM=xterm /usr/bin/htop -d 5"),
        "htop -d 5"
    );
    assert_eq!(program_line("C:\\Tools\\nvim.exe ."), "nvim.exe .");
    assert_eq!(
        program_line("busybox vi /etc/os-release"),
        "vi /etc/os-release"
    );
    assert_eq!(program_line("sudo"), "");
}

#[test]
fn each_wrapper_knows_which_of_its_options_take_a_value() {
    assert_eq!(program_line("nice -n 10 htop"), "htop");
    assert_eq!(program_line("nice -10 htop"), "htop");
    assert_eq!(program_line("time -p htop"), "htop");
    assert_eq!(program_line("ionice -c3 nano x"), "nano x");
    assert_eq!(program_line("ionice -c 2 -n 7 nano x"), "nano x");
    assert_eq!(
        program_line("sudo nice -n 5 ionice -c3 less log"),
        "less log"
    );
    assert_eq!(program_line("stdbuf -o L less log"), "less log");
    assert_eq!(program_line("doas -u www vim index.html"), "vim index.html");
}

#[test]
fn a_matcher_matches_the_program_behind_wrappers() {
    let matcher = Matcher::new(TuiMatcher {
        command: Some(r"^nano\b".into()),
        title: None,
        alt_screen_only: true,
    })
    .unwrap();
    assert!(matcher.matches_command("sudo nano /etc/hosts"));
    assert!(matcher.matches_command("ionice -c3 nano x"));
    assert!(!matcher.matches_command("nanoc"));
    assert!(
        !matcher.matches_title("nano"),
        "no title regex, no title match"
    );
    assert!(!matcher.applies(false));
}

#[test]
fn a_matcher_needs_a_valid_pattern() {
    let matcher = |command: Option<&str>| {
        Matcher::new(TuiMatcher {
            command: command.map(str::to_owned),
            title: None,
            alt_screen_only: true,
        })
    };
    assert!(matches!(matcher(None), Err(ProfileError::EmptyMatcher)));
    assert!(matches!(
        matcher(Some("(")),
        Err(ProfileError::Regex {
            field: "command",
            ..
        })
    ));
}
