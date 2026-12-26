#![no_main]

#[path = "../../tests/random/frontmatter.rs"]
mod frontmatter;

use frontmatter::{check_fence, check_selection, PIECES};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let damage: String = data
        .iter()
        .take(40)
        .map(|&b| PIECES[b as usize % PIECES.len()])
        .collect();
    check_selection(&damage);

    if let Some((&first, rest)) = data.split_first() {
        let newline = if first & 1 == 0 { "\n" } else { "\r\n" };
        let key = ["---title", "----", "---é"][(first as usize / 2) % 3];
        let space: String = rest
            .iter()
            .map(|b| if b & 1 == 0 { ' ' } else { '\t' })
            .collect();
        check_fence(newline, &space, key);
    }
});
