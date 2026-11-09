//! Archiving and unarchiving a chat, and deleting or leaving one, from its row in the chat list.
use crate::{
    Telegram,
    auth::decode,
    chats::{ARCHIVE_FOLDER, Peer, input_channel},
    rpc::Rpc,
};
use grammers_tl_types::{self as tl, Serializable};
use view::prelude::*;

const MAIN_FOLDER: i32 = 0;

impl Telegram {
    pub(crate) fn archive_chat(&mut self, peer: Peer, archived: bool, cx: &mut Context<Self>) {
        self.chats.revealed = None;
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let folder_id = match archived {
            true => ARCHIVE_FOLDER,
            false => MAIN_FOLDER,
        };
        let body = tl::functions::folders::EditPeerFolders {
            folder_peers: vec![
                tl::types::InputFolderPeer {
                    peer: input,
                    folder_id,
                }
                .into(),
            ],
        }
        .to_bytes();
        self.call(Rpc::Archive, body, cx);
        cx.notify();
    }

    pub(crate) fn archive_reply(
        &mut self,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let updates = decode::<tl::enums::Updates>(body)?;
        self.receive_updates(updates, cx);
        Ok(())
    }

    pub(crate) fn moved_to_folder(&mut self, folder_peers: Vec<tl::enums::FolderPeer>) {
        for tl::enums::FolderPeer::Peer(moved) in folder_peers {
            let peer = Peer::from_tl(&moved.peer);
            if let Some(dialog) = self
                .chats
                .dialogs
                .iter_mut()
                .find(|dialog| dialog.peer == peer)
            {
                dialog.state.archived = moved.folder_id == ARCHIVE_FOLDER;
            }
        }
    }

    pub(crate) fn ask_to_delete_chat(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.chats.revealed = None;
        self.chats.deleting = Some(peer);
        cx.notify();
    }

    pub(crate) fn keep_chat(&mut self, cx: &mut Context<Self>) {
        self.chats.deleting = None;
        cx.notify();
    }

    pub(crate) fn delete_chat(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.chats.deleting.take() else {
            return;
        };
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        match (peer, input) {
            (Peer::Channel(_), tl::enums::InputPeer::Channel(channel)) => {
                let body = tl::functions::channels::LeaveChannel {
                    channel: input_channel(&channel),
                }
                .to_bytes();
                self.call(Rpc::ChatLeft(peer), body, cx);
            }
            (Peer::Group(chat_id), _) => {
                let body = tl::functions::messages::DeleteChatUser {
                    revoke_history: false,
                    chat_id,
                    user_id: tl::enums::InputUser::UserSelf,
                }
                .to_bytes();
                self.call(Rpc::ChatLeft(peer), body, cx);
            }
            (_, input) => self.clear_chat(peer, input, cx),
        }
        cx.notify();
    }

    fn clear_chat(&mut self, peer: Peer, input: tl::enums::InputPeer, cx: &mut Context<Self>) {
        let body = tl::functions::messages::DeleteHistory {
            just_clear: false,
            revoke: false,
            peer: input,
            max_id: 0,
            min_date: None,
            max_date: None,
        }
        .to_bytes();
        self.call(Rpc::ChatCleared(peer), body, cx);
    }

    pub(crate) fn chat_left(
        &mut self,
        peer: Peer,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let updates = decode::<tl::enums::Updates>(body)?;
        self.receive_updates(updates, cx);
        match peer {
            Peer::Group(_) => {
                let input = self.input_peer(peer)?;
                self.clear_chat(peer, input, cx);
            }
            _ => self.chat_gone(peer, cx),
        }
        Ok(())
    }

    pub(crate) fn chat_cleared(
        &mut self,
        peer: Peer,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::messages::AffectedHistory::History(affected) = decode(body)?;
        self.advance_past_my_own_change(affected.pts, affected.pts_count, cx);
        if affected.offset > 0 {
            let input = self.input_peer(peer)?;
            self.clear_chat(peer, input, cx);
            return Ok(());
        }
        self.chat_gone(peer, cx);
        Ok(())
    }

    fn chat_gone(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.chats.dialogs.retain(|dialog| dialog.peer != peer);
        let gone_chat_is_open = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == peer);
        if gone_chat_is_open {
            self.history = None;
        }
        let gone_forum_is_open = self
            .forum
            .open
            .as_ref()
            .is_some_and(|topics| topics.peer == peer);
        if gone_forum_is_open {
            self.forum.open = None;
        }
        cx.notify();
    }
}
