//! Own the local image advertised to other MPRIS applications.

use super::super::desktop_artwork::Artwork as Pipeline;
use crate::platform::player_thumbnails::Samples;
use riina_core::Playback;
use std::io::Write;
use tempfile::NamedTempFile;

#[derive(Default)]
pub(super) struct Artwork(Pipeline<Published>);

impl Artwork {
    pub(super) fn retain_generation(&mut self, generation: Option<u64>) {
        self.0.retain_generation(generation);
    }

    pub(super) fn synchronize(
        &mut self,
        state: &Playback,
        samples: Option<&Samples>,
        thumbnail_preview_enabled: bool,
    ) -> Option<String> {
        self.0
            .synchronize(state, samples, thumbnail_preview_enabled, Published::write)
            .map(|file| file.uri.clone())
    }
}

struct Published {
    uri: String,
    _file: NamedTempFile,
}

impl Published {
    fn write(bytes: Vec<u8>) -> Option<Self> {
        let mut file = tempfile::Builder::new()
            .prefix("riina-mpris-")
            .suffix(".jpg")
            .tempfile()
            .ok()?;
        file.write_all(&bytes).ok()?;
        let uri = url::Url::from_file_path(file.path()).ok()?.into();
        Some(Self { uri, _file: file })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::system_media_session::desktop_artwork::playback_with_external_cover;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn external_cover_is_published_for_its_generation_and_removed_on_replacement() {
        let mut state = playback_with_external_cover();
        let mut artwork = Artwork::default();
        let deadline = Instant::now() + Duration::from_secs(3);
        let uri = loop {
            if let Some(uri) = artwork.synchronize(&state, None, false) {
                break uri;
            }
            assert!(
                Instant::now() < deadline,
                "cover worker did not publish an image"
            );
            thread::sleep(Duration::from_millis(10));
        };
        let file = url::Url::parse(&uri).unwrap().to_file_path().unwrap();
        let decoded = image::open(&file).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (96, 64));
        assert_eq!(artwork.synchronize(&state, None, false), Some(uri));

        artwork.retain_generation(Some(state.generation));
        assert!(file.is_file());
        state.generation += 1;
        artwork.retain_generation(Some(state.generation));
        assert!(!file.exists());
        state.tracks = Default::default();
        assert_eq!(artwork.synchronize(&state, None, false), None);
    }
}
