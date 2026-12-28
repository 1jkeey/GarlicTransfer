//! Game names by title ID (data/titles.tsv.gz, made by scripts/compress-titles.cjs).
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

static LIST: &[u8] = include_bytes!("../../../data/titles.tsv.gz");

fn titles() -> &'static HashMap<&'static str, &'static str> {
    static TEXT: OnceLock<String> = OnceLock::new();
    static TITLES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TITLES.get_or_init(|| {
        let text = TEXT.get_or_init(|| {
            let mut text = String::new();
            flate2::read::GzDecoder::new(LIST).read_to_string(&mut text).expect("the title list is valid");
            text
        });
        text.lines().filter_map(|line| line.split_once('\t')).collect()
    })
}

pub fn title_name(id: &str) -> String {
    titles().get(id.to_uppercase().as_str()).copied().unwrap_or("Unknown title").into()
}
