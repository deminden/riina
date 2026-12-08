//! Collect ordered subtitle files and keep VobSub sidecars in their source group.
use crate::open_subtitles::MAX_SUBTITLE_BYTES;
use crate::subtitles::SubtitleProviderError;
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

pub(super) const MAX_ENTRIES: usize = 128;
const MAX_SET_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Download {
    Single {
        name: String,
        data: Vec<u8>,
    },
    VobSub {
        name: String,
        index: Vec<u8>,
        packets: Vec<u8>,
    },
}

struct Member {
    archive: Option<usize>,
    path: PathBuf,
    data: Vec<u8>,
}

impl Member {
    fn pair_key(&self) -> (Option<usize>, PathBuf) {
        (self.archive, self.path.with_extension(""))
    }
}

#[derive(Default)]
pub(super) struct Files {
    members: Vec<Member>,
    uncompressed: u64,
    next_archive: usize,
}

impl Files {
    pub(super) fn add(&mut self, name: &str, data: Vec<u8>) -> Result<(), SubtitleProviderError> {
        if data.is_empty() {
            return Err("Assrt returned an empty subtitle file.".into());
        }
        let path = PathBuf::from(name.replace('\\', "/"));
        if has_extension(&path, "zip") || data.starts_with(b"PK\x03\x04") {
            return self.add_archive(data);
        }
        self.push(None, path, data)
    }

    fn add_archive(&mut self, data: Vec<u8>) -> Result<(), SubtitleProviderError> {
        let mut archive = zip::ZipArchive::new(Cursor::new(data))
            .map_err(|_| "Assrt returned an invalid subtitle ZIP archive.")?;
        if archive.len() > MAX_ENTRIES {
            return Err("Assrt's subtitle archive contains too many files.".into());
        }
        let archive_id = self.next_archive;
        self.next_archive += 1;
        for index in 0..archive.len() {
            let entry = archive
                .by_index(index)
                .map_err(|_| "Assrt's subtitle archive could not be read.")?;
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            if entry.is_dir()
                || entry.is_symlink()
                || !supported_member(&path)
                || entry.size() == 0
                || entry.size() > MAX_SUBTITLE_BYTES
            {
                continue;
            }
            let limit = self.remaining_bytes();
            if entry.size() > limit {
                return Err("Assrt's subtitle set exceeds the download size limit.".into());
            }
            let mut data = Vec::with_capacity(entry.size() as usize);
            entry
                .take(limit + 1)
                .read_to_end(&mut data)
                .map_err(|_| "Assrt's subtitle archive entry could not be read.")?;
            self.push(Some(archive_id), path, data)?;
        }
        Ok(())
    }

    fn remaining_bytes(&self) -> u64 {
        MAX_SUBTITLE_BYTES.min(MAX_SET_BYTES - self.uncompressed)
    }

    fn push(
        &mut self,
        archive: Option<usize>,
        path: PathBuf,
        data: Vec<u8>,
    ) -> Result<(), SubtitleProviderError> {
        if data.is_empty() || data.len() as u64 > self.remaining_bytes() {
            return Err(
                "Assrt's subtitle set contains an empty file or exceeds the size limit.".into(),
            );
        }
        if self.members.len() == MAX_ENTRIES {
            return Err("Assrt's subtitle set contains too many files.".into());
        }
        self.uncompressed += data.len() as u64;
        self.members.push(Member {
            archive,
            path,
            data,
        });
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Vec<Download>, SubtitleProviderError> {
        let mut packets = HashMap::new();
        let mut entries = Vec::new();
        for member in self.members {
            if has_extension(&member.path, "sub") {
                packets.entry(member.pair_key()).or_insert(member.data);
            } else {
                entries.push(member);
            }
        }
        let downloads = entries
            .into_iter()
            .filter_map(|member| {
                let name = member.path.file_name()?.to_str()?.to_owned();
                if has_extension(&member.path, "idx") {
                    let packets = packets.remove(&member.pair_key())?;
                    Some(Download::VobSub {
                        name,
                        index: member.data,
                        packets,
                    })
                } else {
                    Some(Download::Single {
                        name,
                        data: member.data,
                    })
                }
            })
            .collect::<Vec<_>>();
        if downloads.is_empty() {
            return Err(
                "Assrt's download contains no supported subtitle files or complete VobSub pairs."
                    .into(),
            );
        }
        Ok(downloads)
    }
}

pub(super) fn supported_payload(name: &str) -> bool {
    supported_member(Path::new(name)) || has_extension(Path::new(name), "zip")
}

fn supported_member(path: &Path) -> bool {
    ["srt", "ass", "ssa", "vtt", "sup", "idx", "sub"]
        .iter()
        .any(|extension| has_extension(path, extension))
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

#[cfg(test)]
mod tests;
