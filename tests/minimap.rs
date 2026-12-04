mod common;
use common::ed;
use tvim::keys::parse;
use tvim::ui::Tvim;

const W: usize = 100;
const H: usize = 30;

fn shown(t: &Tvim) -> Vec<String> {
    tinsel::with_color_mode(tinsel::ColorMode::None, || {
        tinsel::app::snapshot(t, W, H)
            .plain()
            .lines()
            .map(String::from)
            .collect()
    })
}

fn braille(line: &str) -> bool {
    line.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
}

fn long() -> String {
    (1..=300)
        .map(|n| format!("line {n} of the file"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn set_minimap_draws_the_file_down_the_right() {
    let mut t = Tvim::new(ed(&long()));
    assert!(!shown(&t).iter().any(|l| braille(l)), "off to begin with");
    t.editor.keys(&parse(":set mm<CR>"));
    let screen = shown(&t);
    let rows = screen.iter().filter(|l| braille(l)).count();
    assert!(rows > 10, "{}", screen.join("\n"));
    let edge = screen
        .iter()
        .find(|l| braille(l))
        .unwrap()
        .chars()
        .position(|c| c != ' ' && ('\u{2800}'..='\u{28ff}').contains(&c));
    assert!(edge.unwrap() >= W - 12, "on the right: {edge:?}");
}

#[test]
fn nothing_points_beside_the_map() {
    let mut t = Tvim::new(ed(&long()));
    t.editor.keys(&parse(":set mm<CR>7j"));
    assert!(
        !shown(&t).iter().any(|l| l.contains('▸')),
        "the band shows what's in view instead"
    );
}
