pub mod alerts;
pub mod bibles;
pub mod book_names;
pub mod custom;
pub mod favourites;
pub mod library;
pub mod media;
pub mod playlists;
pub mod sidecar;
pub mod slide_notes;
pub mod songs;
pub mod themes;
pub mod usage;

use std::path::{Path, PathBuf};

use self::alerts::AlertStore;
use self::bibles::BibleStore;
use self::custom::CustomStore;
use self::favourites::Favourites;
use self::library::FolderLibrary;
use self::slide_notes::SlideNotes;
use self::playlists::Playlists;
use self::songs::SongStore;
use self::themes::ThemeStore;
use self::usage::UsageStore;

pub struct Database {
    pub data_dir: PathBuf,
    pub songs: SongStore,
    pub bibles: BibleStore,
    pub custom: CustomStore,
    pub usage: UsageStore,
    pub themes: ThemeStore,
    pub alerts: AlertStore,
    /// OpenLP's media library (media/media.sqlite): videos and audio.
    pub media: FolderLibrary,
    /// OpenLP's Images library (images/images.sqlite).
    pub images: FolderLibrary,
    /// OpenLP's Presentations library (presentations/presentations.sqlite).
    pub presentations: FolderLibrary,
    /// Starred songs (openworship_favourites.json; OpenLP doesn't read it).
    pub favourites: Favourites,
    /// Team notes on slides (openworship_slide_notes.json; OpenLP doesn't read it).
    pub slide_notes: SlideNotes,
    /// Music playlists (openworship_playlists.json; OpenLP doesn't read it).
    pub playlists: Playlists,
}

impl Database {
    pub fn open(data_dir: PathBuf) -> anyhow::Result<Self> {
        let songs = SongStore::open(&data_dir.join("songs").join("songs.sqlite"))?;
        let bibles = BibleStore::open(&data_dir.join("bibles"))?;
        let custom = CustomStore::open(&data_dir.join("custom").join("custom.sqlite"))?;
        let usage = UsageStore::open(&data_dir.join("songusage").join("songusage.sqlite"))?;
        let themes = ThemeStore::open(&data_dir.join("themes"))?;
        let alerts = AlertStore::open(&data_dir.join("alerts").join("alerts.sqlite"));
        let media = FolderLibrary::open(&data_dir.join("media").join("media.sqlite"), &data_dir, None);
        let images = FolderLibrary::open(&data_dir.join("images").join("images.sqlite"), &data_dir, Some(4));
        let presentations =
            FolderLibrary::open(&data_dir.join("presentations").join("presentations.sqlite"), &data_dir, None);
        let favourites = Favourites::open(&data_dir);
        // Songs deleted while OpenWorship wasn't running (in OpenLP, say) lose their star.
        favourites.prune(songs.count(), |ids| songs.song_briefs(ids).into_keys().collect());
        let slide_notes = SlideNotes::open(&data_dir);
        let playlists = Playlists::open(&data_dir);
        {
            // Notes of songs / custom slides deleted elsewhere go too; a library that can't be
            // read (or is empty) keeps its notes. Service items are pruned by AppState.
            let noted = slide_notes.song_ids();
            let song_ids: Option<std::collections::HashSet<i64>> =
                (songs.count() > 0).then(|| songs.song_briefs(&noted).into_keys().collect());
            let custom_ids: Option<std::collections::HashSet<i64>> = custom
                .list("")
                .ok()
                .filter(|l| !l.is_empty())
                .map(|l| l.into_iter().map(|c| c.id).collect());
            slide_notes.prune(song_ids.as_ref(), custom_ids.as_ref(), None);
        }

        Ok(Self {
            data_dir,
            songs,
            bibles,
            custom,
            usage,
            themes,
            alerts,
            media,
            images,
            presentations,
            favourites,
            slide_notes,
            playlists,
        })
    }
}

/// Auto-detect OpenLP's Data directory on macOS, Windows, or Linux if `--data-dir` wasn't passed.
pub fn detect_openlp_data_dir() -> PathBuf {
    if let Some(data_local) = dirs::data_dir() {
        // macOS: ~/Library/Application Support/openlp/Data
        let mac = data_local.join("openlp").join("Data");
        if mac.exists() {
            return mac;
        }
        // Windows: %APPDATA%\openlp\data
        let win = data_local.join("openlp").join("data");
        if win.exists() {
            return win;
        }
        // Linux: ~/.local/share/openlp
        let linux = data_local.join("openlp");
        if linux.exists() {
            return linux;
        }
    }
    // No OpenLP here: our own library, in one place however the program is started (from its
    // shortcut or with Windows, which start it in different folders). 0.1.0 made a "data" folder
    // where it was started, usually next to the program: one that exists stays in use.
    let beside_program = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("data")));
    own_data_dir(
        [beside_program, Some(Path::new("./data").to_path_buf())].into_iter().flatten(),
        dirs::data_local_dir(),
    )
}

fn own_data_dir(earlier: impl IntoIterator<Item = PathBuf>, local: Option<PathBuf>) -> PathBuf {
    earlier.into_iter().find(|p| p.is_dir()).unwrap_or_else(|| match local {
        Some(l) => l.join("OpenWorship").join("data"),
        None => Path::new("./data").to_path_buf(),
    })
}

#[cfg(test)]
mod data_dir_tests {
    use super::own_data_dir;

    #[test]
    fn one_place_for_our_own_library_unless_there_already_is_one() {
        let t = tempfile::tempdir().unwrap();
        let (beside, local) = (t.path().join("program/data"), t.path().join("local"));
        assert_eq!(own_data_dir([beside.clone()], Some(local.clone())), local.join("OpenWorship").join("data"));
        std::fs::create_dir_all(&beside).unwrap();
        assert_eq!(own_data_dir([beside.clone()], Some(local)), beside);
    }
}
