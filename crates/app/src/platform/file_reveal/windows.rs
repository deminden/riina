use super::super::windows::shell_items::{Apartment, ItemIdList};
use ::windows::Win32::UI::Shell::{Common::ITEMIDLIST, ILFindLastID, SHOpenFolderAndSelectItems};
use std::{collections::BTreeMap, io, path::PathBuf};

pub(super) fn reveal(paths: &[PathBuf]) -> io::Result<()> {
    let _apartment = Apartment::initialize()?;
    if let [path] = paths {
        let item = ItemIdList::parse(path)?;
        // SAFETY: with no child array Explorer opens the parent of this absolute item ID.
        return unsafe { SHOpenFolderAndSelectItems(item.as_ptr(), None, 0) }
            .map_err(io::Error::other);
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for path in paths {
        let folder = path
            .parent()
            .ok_or_else(|| io::Error::other("The file has no parent folder"))?;
        groups.entry(folder).or_default().push(path);
    }
    for (folder, files) in groups {
        let parent = ItemIdList::parse(folder)?;
        let items = files
            .into_iter()
            .map(|path| ItemIdList::parse(path))
            .collect::<io::Result<Vec<_>>>()?;
        let children: Vec<*const ITEMIDLIST> = items
            .iter()
            .map(|item| {
                // SAFETY: the relative child points into the retained absolute ID list.
                unsafe { ILFindLastID(item.as_ptr()).cast_const() }
            })
            .collect();
        // SAFETY: both the parent and all relative child IDs remain live for this call.
        unsafe { SHOpenFolderAndSelectItems(parent.as_ptr(), Some(&children), 0) }
            .map_err(io::Error::other)?;
    }
    Ok(())
}
