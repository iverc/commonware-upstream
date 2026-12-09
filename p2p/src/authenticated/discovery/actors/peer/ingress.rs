use crate::authenticated::{connection::KillSwitch, discovery::types};
use commonware_actor::mailbox::{self, UnreliablePolicy};
use commonware_runtime::Metrics;
use commonware_utils::{Array, channel::oneshot};
use std::{collections::VecDeque, fmt, num::NonZeroUsize, sync::Arc};

/// Messages that can be sent to the peer [super::Actor].
///
/// `S` is the suite a peer set registers for a peer, and `G` the signature of an address record.
#[derive(Clone, Debug)]
pub enum Message<N: Array, S, G> {
    /// Send a bit vector to the peer, with the primary peers of every tracked peer set and the
    /// suite each set registers for them. A [types::PeersAt] the connection receives from then on
    /// is read against the set it names among them.
    BitVec(types::BitVec, Arc<types::Sets<N, S>>),

    /// Send a list of [types::Info] to the peer, each signed by the key its name is.
    Peers(Vec<types::Info<N, G>>),

    /// Send a list of [types::Info] for one peer set to the peer.
    PeersAt(types::PeersAt<N, G>),
}

impl<N: Array, S, G> UnreliablePolicy for Message<N, S, G> {
    type Overflow = VecDeque<Self>;

    fn handle(_overflow: &mut Self::Overflow, _message: Self) -> bool {
        false
    }
}

pub struct Mailbox<N: Array, S, G> {
    sender: mailbox::UnreliableSender<Message<N, S, G>>,
    kill: KillSwitch,
}

impl<N: Array, S: Send + Sync + 'static, G: Send + 'static> Mailbox<N, S, G> {
    #[allow(clippy::type_complexity)]
    pub(crate) fn new(
        metrics: impl Metrics,
        size: NonZeroUsize,
    ) -> (
        Self,
        mailbox::UnreliableReceiver<Message<N, S, G>>,
        oneshot::Receiver<()>,
    ) {
        let (sender, receiver) = mailbox::new_unreliable(metrics, size);
        let (kill, killed) = KillSwitch::new();
        (Self { sender, kill }, receiver, killed)
    }

    pub fn bit_vec(&self, bit_vec: types::BitVec, sets: Arc<types::Sets<N, S>>) {
        let _ = self.sender.enqueue(Message::BitVec(bit_vec, sets));
    }

    pub fn peers(&self, peers: Vec<types::Info<N, G>>) {
        let _ = self.sender.enqueue(Message::Peers(peers));
    }

    pub fn peers_at(&self, peers: types::PeersAt<N, G>) {
        let _ = self.sender.enqueue(Message::PeersAt(peers));
    }

    pub fn kill(&self) {
        self.kill.trigger();
    }
}

impl<N: Array, S, G> Clone for Mailbox<N, S, G> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            kill: self.kill.clone(),
        }
    }
}

impl<N: Array, S, G> fmt::Debug for Mailbox<N, S, G> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Mailbox").finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use commonware_cryptography::ed25519;
    use commonware_utils::NZUsize;

    #[test]
    fn kill_bypasses_full_gossip_mailbox() {
        let (mailbox, mut receiver, mut killed) =
            Mailbox::<ed25519::PublicKey, (), ed25519::Signature>::new(
                crate::utils::mocks::Metrics,
                NZUsize!(1),
            );
        mailbox.peers(Vec::new());
        mailbox.peers(Vec::new());
        mailbox.kill();

        assert_eq!(killed.try_recv(), Ok(()));
        assert!(matches!(receiver.try_recv(), Ok(Message::Peers(_))));
        assert!(receiver.try_recv().is_err());
    }
}
