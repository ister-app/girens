//! What goes beyond looking and playing on an Ister server: fetching one
//! item anew, the folders of the photos, the views a user keeps, who is
//! in an album of photos, and sending files into a library.

use girens_core::upload as words;
use girens_ister::admin::RootOwner;
use girens_ister::library_upload::{Entry, Plan, Refused};
use girens_ister::IsterServer;
use girens_model::time::Duration;
use girens_model::ItemId;

use crate::diagnostics::{line, ReportLine};
use crate::error::BridgeError;
use crate::types::{items, Item, Kind, SmartRule};
use crate::Bridge;

/// A folder at the top of a library of photos, and who it is for.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct PhotoFolderOwner {
    pub id: String,
    /// Empty for the photos that are in no folder.
    pub name: String,
    /// The directory and the library it is in.
    pub place: String,
    /// The user it belongs to, when it is one.
    pub owner_id: Option<String>,
    pub owner_name: Option<String>,
    pub for_all: bool,
    /// The album the folder is of: such a folder cannot be given away.
    pub album: Option<String>,
    pub photos: u32,
}

impl From<girens_ister::admin::PhotoRoot> for PhotoFolderOwner {
    fn from(root: girens_ister::admin::PhotoRoot) -> Self {
        Self {
            id: root.id,
            name: root.name,
            place: format!("{} · {}", root.directory.library.name, root.directory.name),
            owner_name: root.owner.as_ref().map(|owner| owner.name.clone().unwrap_or_else(|| owner.id.clone())),
            owner_id: root.owner.map(|owner| owner.id),
            for_all: root.visible_to_all,
            album: root.album_name,
            photos: root.photo_count,
        }
    }
}

/// A view of the user: rules that pick from a library what fits them.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct SavedView {
    /// Empty for one that is not kept yet.
    pub id: String,
    pub name: String,
    /// What it shows: artists, albums, tracks, films, shows or episodes.
    pub holds: Kind,
    /// The id of the library it is of; none for one over every library.
    pub section: Option<String>,
    /// Whether one rule that fits is enough, rather than all of them.
    pub any: bool,
    pub rules: Vec<SmartRule>,
    /// How many it shows at most.
    pub limit: Option<u32>,
    /// The order: `titleSort:asc`, `addedAt:desc`, …
    pub sort: Option<String>,
    /// Whether the rules are a plain list. One with rules within rules,
    /// made elsewhere, can be looked at and deleted but not changed.
    pub plain: bool,
}

impl From<girens_ister::views::View> for SavedView {
    fn from(view: girens_ister::views::View) -> Self {
        Self {
            id: view.id,
            name: view.name,
            holds: view.holds.into(),
            section: view.section.map(|section| section.to_string()),
            any: view.any,
            rules: view
                .rules
                .into_iter()
                .map(|rule| SmartRule {
                    field: rule.field,
                    operator: rule.operator,
                    value: rule.value,
                })
                .collect(),
            limit: view.limit,
            sort: view.sort,
            plain: view.plain,
        }
    }
}

impl From<SavedView> for girens_ister::views::View {
    fn from(view: SavedView) -> Self {
        Self {
            id: view.id,
            name: view.name,
            holds: view.holds.into(),
            section: view.section.as_deref().map(ItemId::new),
            any: view.any,
            rules: view
                .rules
                .into_iter()
                .map(|rule| girens_model::model::SmartRule {
                    field: rule.field,
                    operator: rule.operator,
                    value: rule.value,
                })
                .collect(),
            limit: view.limit,
            sort: view.sort,
            plain: view.plain,
        }
    }
}

/// Somebody in an album of photos, or somebody who could be.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct AlbumMember {
    pub id: String,
    pub name: String,
    /// What they may do: `VIEWER` looks, `CONTRIBUTOR` adds photos too,
    /// `MANAGER` also says who is in it. None for who is not in it.
    pub role: Option<String>,
}

/// Who is in an album of photos, and whom the user could add.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct AlbumMembers {
    pub members: Vec<AlbumMember>,
    pub others: Vec<AlbumMember>,
}

/// A directory of a library, to send files to or to have checked.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct ServerDirectory {
    pub id: String,
    pub name: String,
    pub library_id: String,
    pub library: String,
    /// `MOVIE`, `SHOW`, `MUSIC`, `BOOK`, `COMIC`, `PHOTO` and so on.
    pub kind: String,
    /// What there is to know before choosing it: the library, where it
    /// is, and how much room is left or that it cannot be written to.
    pub about: String,
    /// The node that has it; calls about the directory name it.
    pub node: Option<String>,
    pub writable: bool,
}

/// A file of what is sent: where it is in the folder that was chosen,
/// with `/` between the parts, and how large it is.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct UploadEntry {
    pub path: String,
    pub size: u64,
}

/// What is sent into a library and where it goes.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct UploadPlan {
    /// [`ServerDirectory::id`] and [`ServerDirectory::node`].
    pub directory: String,
    pub node: Option<String>,
    /// The folder of the directory it goes under, such as the artist of
    /// an album; none for the root.
    pub under: Option<String>,
    /// What the folder is called on the server. Without a name what is in
    /// it lands right under `under`: a folder full of artists.
    pub name: Option<String>,
    /// Whether a file that is there already is replaced.
    pub overwrite: bool,
    pub entries: Vec<UploadEntry>,
}

impl From<UploadPlan> for Plan {
    fn from(plan: UploadPlan) -> Self {
        let filled = |text: Option<String>| text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        Self {
            directory_id: plan.directory,
            target_parent: filled(plan.under),
            root_name: filled(plan.name),
            overwrite: plan.overwrite,
            entries: plan
                .entries
                .into_iter()
                .map(|entry| Entry {
                    relative_path: entry.path,
                    size: entry.size,
                })
                .collect(),
        }
    }
}

/// What the server would do with an [`UploadPlan`], before anything is
/// sent.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct UploadPreview {
    /// How much would be sent and how much is left out, as a sentence.
    pub summary: String,
    /// The folders it makes or adds to, with what the server takes each
    /// for. A warning marks one that is likely in the wrong place.
    pub folders: Vec<ReportLine>,
    /// Every file with what becomes of it: good is sent, a warning is
    /// left out, bad cannot be stored.
    pub files: Vec<ReportLine>,
    /// How many files and bytes would really be sent.
    pub count: u32,
    pub bytes: u64,
}

/// A file the server takes in an upload.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct UploadFile {
    pub id: String,
    /// [`UploadEntry::path`] of the file.
    pub path: String,
    pub size: u64,
    /// How large a piece the server wants, see [`Bridge::upload_piece`].
    pub piece: u64,
    /// How much of it the server has.
    pub received: u64,
    /// Whether there is still something of it to send or to close.
    pub open: bool,
}

/// An upload the server takes files for.
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web_type)]
#[derive(Debug, Clone, uniffi::Record)]
pub struct UploadSession {
    pub id: String,
    /// Whether the server still takes files for it.
    pub active: bool,
    pub files: Vec<UploadFile>,
}

impl From<girens_ister::library_upload::Session> for UploadSession {
    fn from(session: girens_ister::library_upload::Session) -> Self {
        Self {
            active: session.status == "ACTIVE",
            id: session.session_id,
            files: session
                .files
                .into_iter()
                .map(|file| UploadFile {
                    open: file.open(),
                    id: file.file_id,
                    path: file.relative_path,
                    size: file.size,
                    piece: file.chunk_size.max(1),
                    received: file.received_bytes,
                })
                .collect(),
        }
    }
}

fn member(named: girens_ister::photos::Named, role: Option<String>) -> AlbumMember {
    AlbumMember {
        id: named.id,
        name: named.name,
        role,
    }
}

/// How often a piece is tried again before the upload gives up.
const TRIES: u32 = 5;

#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
#[cfg_attr(target_arch = "wasm32", girens_bridge_macros::web)]
impl Bridge {
    /// Whether the server can fetch anew what it tells of this item
    /// alone: a film, a show, an episode, an artist, an album or a track.
    pub fn has_refresh(&self, item: String) -> bool {
        IsterServer::has_refresh(ItemId::new(&item))
    }

    /// Has the server throw away and fetch anew what it tells of one item
    /// and its pictures. Admin only.
    pub async fn refresh_item(&self, item: String) -> Result<(), BridgeError> {
        self.admin(move |server| async move { server.refresh_item(ItemId::new(&item)).await })
            .await
    }

    /// Has the server look for new episodes of every podcast.
    pub async fn refresh_podcasts(&self) -> Result<(), BridgeError> {
        self.admin(|server| async move { server.refresh_podcasts().await }).await
    }

    /// The folders the photos are in, with who each is for. Admin only.
    pub async fn photo_folder_owners(&self) -> Result<Vec<PhotoFolderOwner>, BridgeError> {
        self.admin(|server| async move {
            Ok(server.photo_roots().await?.into_iter().map(PhotoFolderOwner::from).collect())
        })
        .await
    }

    /// Gives a folder of photos to the user `user`, or without one to
    /// everybody (`for_all`) or to nobody.
    pub async fn set_photo_folder_owner(
        &self,
        folder: String,
        user: Option<String>,
        for_all: bool,
    ) -> Result<PhotoFolderOwner, BridgeError> {
        self.admin(move |server| async move {
            let owner = match (user, for_all) {
                (Some(user), _) => RootOwner::User(user),
                (None, true) => RootOwner::Everybody,
                (None, false) => RootOwner::Nobody,
            };
            Ok(server.set_photo_root_owner(&folder, &owner).await?.into())
        })
        .await
    }

    /// What a view of this library can show, the kind a library is
    /// browsed by first; nothing for a library that has no views.
    pub fn view_kinds(&self, section: String) -> Vec<Kind> {
        girens_ister::views::kinds_of(ItemId::new(&section))
            .into_iter()
            .map(Kind::from)
            .collect()
    }

    /// The views of the user by name: those of one library, with the ones
    /// over every library that show what it has, or all without one.
    pub async fn saved_views(&self, section: Option<String>) -> Result<Vec<SavedView>, BridgeError> {
        self.ister(move |server| async move {
            let section = section.as_deref().map(ItemId::new);
            Ok(server.views(section).await?.into_iter().map(SavedView::from).collect())
        })
        .await
    }

    /// Keeps a view: a new one when its id is empty, else the one with
    /// that id gets the name, rules and order given. Gives it as kept.
    pub async fn save_view(&self, view: SavedView) -> Result<SavedView, BridgeError> {
        self.ister(move |server| async move {
            let wanted = girens_ister::views::View::from(view);
            let kept = if wanted.id.is_empty() {
                server.create_view(&wanted).await?
            } else {
                server.update_view(&wanted).await?
            };
            Ok(kept.into())
        })
        .await
    }

    pub async fn delete_view(&self, view: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.delete_view(&view).await }).await
    }

    /// What fits a view that is kept, as it is now.
    pub async fn view_items(&self, view: String) -> Result<Vec<Item>, BridgeError> {
        self.ister(move |server| async move { Ok(items(&server.view_items(&view).await?)) })
            .await
    }

    /// What fits the rules of a view, without it being kept.
    pub async fn view_preview(&self, view: SavedView) -> Result<Vec<Item>, BridgeError> {
        self.ister(move |server| async move { Ok(items(&server.view_preview(&view.into()).await?)) })
            .await
    }

    /// Who is in an album of photos, and whom the user could add.
    pub async fn photo_album_members(&self, album: String) -> Result<AlbumMembers, BridgeError> {
        self.ister(move |server| async move {
            let (members, others) = server.photo_album_members(&album).await?;
            Ok(AlbumMembers {
                members: members.into_iter().map(|one| member(one.user, Some(one.role))).collect(),
                others: others.into_iter().map(|one| member(one, None)).collect(),
            })
        })
        .await
    }

    /// Lets a user into an album as `role`, changes what they may do
    /// there, or without a role takes them out of it. For who the album
    /// belongs to and its managers.
    pub async fn set_photo_album_member(
        &self,
        album: String,
        user: String,
        role: Option<String>,
    ) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.set_photo_album_member(&album, &user, role.as_deref()).await })
            .await
    }

    /// Takes the user out of an album somebody else let them into.
    pub async fn leave_photo_album(&self, album: String) -> Result<(), BridgeError> {
        self.ister(move |server| async move { server.leave_photo_album(&album).await })
            .await
    }

    /// The directories of the libraries, of one library or of all: to
    /// send files to, and to have checked for files that are gone. Admin
    /// only.
    pub async fn server_directories(&self, library: Option<String>) -> Result<Vec<ServerDirectory>, BridgeError> {
        self.admin(move |server| async move {
            Ok(server
                .upload_directories(library.as_deref())
                .await?
                .into_iter()
                .map(|directory| ServerDirectory {
                    about: words::directory_about(&directory),
                    id: directory.id,
                    name: directory.name,
                    library_id: directory.library_id,
                    library: directory.library_name,
                    kind: directory.library_type,
                    node: directory.node_url,
                    writable: directory.writable,
                })
                .collect())
        })
        .await
    }

    /// What the server would make of every file of a plan, before any of
    /// it is sent.
    pub async fn upload_preview(&self, plan: UploadPlan) -> Result<UploadPreview, BridgeError> {
        self.admin(move |server| async move {
            let node = plan.node.clone();
            let preview = server.upload_preview(node.as_deref(), &plan.into()).await?;
            Ok(UploadPreview {
                summary: words::summary(&preview),
                folders: preview.roots.iter().map(|root| line(words::root_line(root))).collect(),
                files: preview.entries.iter().map(|entry| line(words::file_line(entry))).collect(),
                count: preview.upload_files,
                bytes: preview.upload_bytes,
            })
        })
        .await
    }

    /// Has the server take the files of a plan. Each of
    /// [`UploadSession::files`] that is open is then sent in pieces with
    /// [`Self::upload_piece`] and closed with [`Self::finish_upload_file`].
    pub async fn start_upload(&self, plan: UploadPlan) -> Result<UploadSession, BridgeError> {
        self.admin(move |server| async move {
            let node = plan.node.clone();
            Ok(server.start_upload(node.as_deref(), &plan.into()).await?.into())
        })
        .await
    }

    /// How far an upload is, to go on with it after it was interrupted.
    pub async fn upload_session(&self, node: Option<String>, session: String) -> Result<UploadSession, BridgeError> {
        self.admin(move |server| async move { Ok(server.upload_session(node.as_deref(), &session).await?.into()) })
            .await
    }

    /// Sends the piece of a file that starts at `offset`: at most
    /// [`UploadFile::piece`] bytes, less only at the end of the file.
    /// Gives where the file goes on: that is after this piece, or
    /// somewhere else when the server lost or already had part of it.
    /// A piece the server is too busy for is tried again a few times.
    pub async fn upload_piece(
        &self,
        node: Option<String>,
        session: String,
        file: String,
        offset: u64,
        piece: Vec<u8>,
    ) -> Result<u64, BridgeError> {
        self.admin(move |server| async move {
            let length = piece.len() as u64;
            let mut failures = 0;
            loop {
                match server.upload_piece(node.as_deref(), &session, &file, offset, piece.clone()).await {
                    Ok(now) => return Ok(now.received_bytes.max(offset + length)),
                    Err(Refused::ContinueAt(at)) => return Ok(at),
                    Err(Refused::Never(error)) => return Err(error),
                    Err(Refused::Later(error)) => {
                        failures += 1;
                        if failures >= TRIES {
                            return Err(error);
                        }
                        girens_model::time::sleep(Duration::from_secs(1 << failures)).await;
                    }
                }
            }
        })
        .await
    }

    /// Closes a file all of which was sent: the server puts it in its
    /// place and looks at it.
    pub async fn finish_upload_file(
        &self,
        node: Option<String>,
        session: String,
        file: String,
    ) -> Result<(), BridgeError> {
        self.admin(move |server| async move {
            server.complete_upload(node.as_deref(), &session, &file).await?;
            Ok(())
        })
        .await
    }

    /// Stops an upload; what was sent of unfinished files is thrown away.
    pub async fn stop_upload(&self, node: Option<String>, session: String) -> Result<(), BridgeError> {
        self.admin(move |server| async move {
            server.abort_upload(node.as_deref(), &session).await?;
            Ok(())
        })
        .await
    }

    /// How far an upload is, as a sentence.
    pub fn upload_progress_text(&self, files_done: u32, files: u32, bytes_done: u64, bytes: u64) -> String {
        words::progress(files_done, files, bytes_done, bytes)
    }
}

/// Sending from the files of this device, where the application can name
/// them by a path.
#[cfg(not(target_arch = "wasm32"))]
#[uniffi::export]
impl Bridge {
    /// The files in the folder at `path` and below it, or the one file it
    /// is: what an [`UploadPlan`] is made of. Hidden files are left out.
    pub async fn local_upload_entries(&self, path: String) -> Result<Vec<UploadEntry>, BridgeError> {
        self.on_core(move || async move {
            let found = girens_core::runtime::run(async move {
                tokio::task::spawn_blocking(move || {
                    girens_ister::library_upload::entries_of(std::path::Path::new(&path))
                })
                .await
                .map_err(|err| girens_model::Error::Server(err.to_string()))?
            })
            .await?;
            Ok(found
                .into_iter()
                .map(|(entry, _)| UploadEntry {
                    path: entry.relative_path,
                    size: entry.size,
                })
                .collect())
        })
        .await
    }

    /// Reads the piece of the file `entry` (an [`UploadEntry::path`]) of
    /// the folder at `path` that starts at `offset`, to send it with
    /// [`Self::upload_piece`]. When `path` is a file it is that file.
    pub async fn local_upload_piece(
        &self,
        path: String,
        entry: String,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, BridgeError> {
        self.on_core(move || async move {
            let piece = girens_core::runtime::run(async move {
                use tokio::io::{AsyncReadExt, AsyncSeekExt};
                let root = std::path::PathBuf::from(&path);
                let file = if root.is_file() { root } else { root.join(&entry) };
                let failed = |source| girens_model::Error::Io {
                    path: file.display().to_string(),
                    source,
                };
                let mut source = tokio::fs::File::open(&file).await.map_err(failed)?;
                let mut piece = vec![0u8; length as usize];
                source.seek(std::io::SeekFrom::Start(offset)).await.map_err(failed)?;
                source.read_exact(&mut piece).await.map_err(failed)?;
                Ok::<_, girens_model::Error>(piece)
            })
            .await?;
            Ok(piece)
        })
        .await
    }
}
