//! What the comic-reader says.

use hub_core::Reached;
use hub_pipe::comic::{Progress, Said};

/// What the `lines` say in the end about each comic, the one read last at the end.
pub fn read<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<Progress> {
    let mut comics: Vec<Progress> = Vec::new();
    for Said::Progress(read) in lines.into_iter().filter_map(hub_pipe::read) {
        comics.retain(|other| other.path != read.path);
        comics.push(read);
    }
    comics
}

/// How far `read` is, as Hub keeps it.
pub fn reached(read: &Progress) -> Reached {
    Reached::at(read.page, read.pages, read.finished)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_word_about_each_comic_counts() {
        let read = |path: &str, page, finished, time| Progress {
            path: path.into(),
            page,
            pages: 9,
            finished,
            time,
        };
        let all = [
            read("/a.cbz", 1, false, 5),
            read("/b.cbz", 3, false, 6),
            read("/a.cbz", 9, true, 7),
        ];
        let lines = all
            .clone()
            .map(|read| hub_pipe::line(&Said::Progress(read)).unwrap());
        let lines = lines.iter().map(|line| &**line).chain(["{\"jsonrpc\""]);
        assert_eq!(super::read(lines), all[1..]);
        assert_eq!(reached(&all[2]), Reached::at(9, 9, true));
    }
}
