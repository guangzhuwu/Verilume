//! Edit → Hash of selection…: the SHA-2 family digests of the selected bytes, which is the pair
//! to a checksum someone announces — the log line that quotes an artifact's SHA-256, the download
//! page that lists two, the config whose fingerprint must match across machines. EmEditor puts
//! these under its Convert menu and UltraEdit under Advanced; here it is one dialog that shows
//! SHA-224 through SHA-512 in lowercase hex, each with a copy button, so comparing is a look and
//! not a re-running of `shasum`. MD5 and SHA-1 are deliberately absent: they are the digests
//! whose collisions are already built, and quoting them as integrity proof is the mistake the
//! dialog should not make easy.

use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

use super::document::Banner;
use super::i18n::tr;
use super::VerilumeApp;

/// The largest selection hashed on the UI thread: SHA-256 runs at a few hundred MB/s, so this
/// stays a held breath rather than a frozen window. Bigger inputs want the whole-file digest
/// in File → Properties…, which computes one in the background.
pub const HASH_LIMIT: u64 = 256 << 20;

/// The four algorithms, in the order the dialog lists them.
pub const ALGOS: [&str; 4] = ["SHA-224", "SHA-256", "SHA-384", "SHA-512"];

#[derive(Clone, Default)]
pub struct HashUi {
    pub open: bool,
    /// The digests of the bytes taken when the dialog opened, lowercase hex, in `ALGOS` order.
    pub digests: Option<[String; 4]>,
    /// How many bytes they stand for.
    pub bytes: u64,
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// The four digests of `b`, in `ALGOS` order.
pub fn digests(b: &[u8]) -> [String; 4] {
    [
        hex(&Sha224::digest(b)),
        hex(&Sha256::digest(b)),
        hex(&Sha384::digest(b)),
        hex(&Sha512::digest(b)),
    ]
}

impl VerilumeApp {
    pub(crate) fn open_hash(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() {
            return;
        }
        let (s, e) = d.selection();
        let mut refuse = None;
        let mut taken = None;
        if s == e {
            refuse = Some(tr("Select the bytes to hash first."));
        } else if e - s > HASH_LIMIT {
            refuse = Some(tr(
                "Too large to hash here; see File → Properties… for the file's SHA-256.",
            ));
        } else if let Some(b) = d.buf.read(s..e) {
            taken = Some((digests(&b), e - s));
        }
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if let Some(msg) = refuse {
            d.banner = Some(Banner::Info(msg.into()));
            return;
        }
        if let Some((dg, n)) = taken {
            self.hash_ui.digests = Some(dg);
            self.hash_ui.bytes = n;
            self.hash_ui.open = true;
        }
    }

    /// Closes the dialog and forgets the digests, so the next open shows the next selection
    /// rather than the old bytes' numbers.
    pub(crate) fn close_hash(&mut self) {
        self.hash_ui = HashUi::default();
    }

    pub(super) fn hash_window(&mut self, ctx: &egui::Context) {
        let Some(dg) = self.hash_ui.digests.clone() else {
            self.hash_ui.open = false;
            return;
        };
        let bytes = self.hash_ui.bytes;
        let mut open = self.hash_ui.open;
        let mut copy = None;
        egui::Window::new(tr("Hash of selection"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(trf_bytes(bytes));
                egui::Grid::new("hashes")
                    .num_columns(3)
                    .spacing([12.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        // The algorithm names are proper nouns and stay as written.
                        for (algo, hex) in ALGOS.iter().zip(dg.iter()) {
                            ui.label(*algo);
                            ui.label(egui::RichText::new(hex).monospace().weak());
                            if ui.button(tr("Copy")).clicked() {
                                copy = Some(hex.clone());
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(h) = copy {
            ctx.copy_text(h);
        }
        self.hash_ui.open = open;
        if !open {
            self.close_hash();
        }
    }
}

/// The dialog's first line: how many bytes the digests stand for.
fn trf_bytes(n: u64) -> String {
    format!(
        "{} {}",
        n,
        if n == 1 {
            tr("byte hashed")
        } else {
            tr("bytes hashed")
        }
    )
}
