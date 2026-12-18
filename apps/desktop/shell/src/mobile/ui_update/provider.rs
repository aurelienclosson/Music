//! Immutable, generation-addressed web resources on Tauri's existing local origin.
//! Only the native verified-bundle loader may install a generation in this catalog.

use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    sync::{Arc, RwLock},
};
use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
use tauri::{Assets, Runtime};

use super::manifest::valid_asset_path;

const PREFIX: &str = "/__ui/";
pub(super) const BOOTSTRAP_PREFIX: &str = "/__seaow_bootstrap/";
// Returning None here would let Tauri substitute index.html for a missing script.
// Fail visibly instead, so an incomplete startup cannot appear healthy.
const MISSING_RESOURCE: &[u8] = b"throw new Error('ui_update_resource_unavailable');";

#[derive(Clone)]
pub(super) struct Generation {
    pub release_id: String,
    pub files: BTreeMap<String, Arc<[u8]>>,
}

impl Generation {
    pub fn from_bundle(bundle: &super::store::VerifiedBundle) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        for (key, bytes) in &bundle.files {
            let relative = key
                .strip_prefix('/')
                .filter(|path| valid_asset_path(path))
                .ok_or_else(|| "ui_generation_invalid".to_owned())?;
            files.insert(relative.to_owned(), bytes.clone());
        }
        Ok(Self {
            release_id: bundle.manifest.manifest().release_id.clone(),
            files,
        })
    }
}

struct BootstrapAssets {
    html_path: String,
    html: Arc<[u8]>,
    script_path: Option<String>,
    script: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Catalog {
    generations: BTreeMap<String, Arc<Generation>>,
    order: VecDeque<String>,
    selected: Option<String>,
    bootstrap: Option<BootstrapAssets>,
}

#[derive(Clone, Default)]
pub(super) struct AssetControl(Arc<RwLock<Catalog>>);

impl AssetControl {
    /// Refuse release-ID reuse: old documents must never receive new bytes under
    /// the same immutable URLs, even while an activation is in flight.
    pub fn install(&self, generation: Generation) -> Result<(), String> {
        if !valid_release_id(&generation.release_id)
            || !generation.files.contains_key("index.html")
            || generation.files.keys().any(|path| !valid_asset_path(path))
        {
            return Err("ui_generation_invalid".into());
        }
        let mut catalog = self.0.write().map_err(|_| "ui_assets_lock")?;
        if let Some(previous) = catalog.generations.get(&generation.release_id) {
            if previous.files != generation.files {
                return Err("ui_generation_collision".into());
            }
            return Ok(());
        }
        // Retain three maps at most. Evicted old requests fail explicitly instead
        // of being answered by a different release under the same URL.
        while catalog.generations.len() >= 3 {
            let victim = catalog
                .order
                .iter()
                .find(|id| Some(*id) != catalog.selected.as_ref())
                .cloned()
                .ok_or("ui_generation_limit")?;
            catalog.generations.remove(&victim);
            catalog.order.retain(|id| id != &victim);
        }
        catalog.order.push_back(generation.release_id.clone());
        catalog
            .generations
            .insert(generation.release_id.clone(), Arc::new(generation));
        Ok(())
    }

    pub fn select(&self, release_id: Option<&str>) -> Result<(), String> {
        let mut catalog = self.0.write().map_err(|_| "ui_assets_lock")?;
        if release_id.is_some_and(|id| !catalog.generations.contains_key(id)) {
            return Err("ui_generation_unavailable".into());
        }
        catalog.selected = release_id.map(str::to_owned);
        Ok(())
    }

    pub fn set_bootstrap(&self, token: &str) -> Result<(), String> {
        if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("ui_boot_token".into());
        }
        let argument = serde_json::to_string(token).map_err(|_| "ui_boot_token")?;
        let html_path = format!("{BOOTSTRAP_PREFIX}{token}.html");
        let script_path = format!("{BOOTSTRAP_PREFIX}{token}.js");
        let html = format!(
            "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"color-scheme\" content=\"dark\"><title>Seaow Music</title><body style=\"margin:0;min-height:100vh;display:grid;place-items:center;background:#07070b;color:#fafafa;font:16px system-ui\"><p id=\"status\">Préparation de Seaow Music…</p><script src=\"{script_path}\"></script></body></html>"
        );
        let script = format!(
            "window.__TAURI_INTERNALS__.invoke('ui_update_bootstrap_ready',{{token:{argument}}}).catch(function(){{var el=document.getElementById('status');if(el)el.textContent='Impossible de charger l’interface. Fermez puis rouvrez Seaow Music.';}});"
        );
        self.0.write().map_err(|_| "ui_assets_lock")?.bootstrap = Some(BootstrapAssets {
            html_path,
            html: Arc::from(html.into_bytes()),
            script_path: Some(script_path),
            script: Some(Arc::from(script.into_bytes())),
        });
        Ok(())
    }

    pub fn set_recovery(&self, token: &str) -> Result<(), String> {
        if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("ui_boot_token".into());
        }
        let html: &[u8] = b"<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Seaow Music</title><body style=\"margin:0;padding:24px;background:#07070b;color:#fafafa;font:16px system-ui\"><h1>Seaow Music</h1><p>L'interface n'a pas pu d&eacute;marrer. Fermez puis rouvrez l'application.</p><p>Vos donn&eacute;es sont conserv&eacute;es.</p></body></html>";
        self.0.write().map_err(|_| "ui_assets_lock")?.bootstrap = Some(BootstrapAssets {
            html_path: format!("{BOOTSTRAP_PREFIX}{token}.html"),
            html: Arc::from(html),
            script_path: None,
            script: None,
        });
        Ok(())
    }

    fn bootstrap(&self, path: &str) -> Option<Vec<u8>> {
        let catalog = self.0.read().ok()?;
        let boot = catalog.bootstrap.as_ref()?;
        if boot.html_path == path {
            return Some(boot.html.to_vec());
        }
        if boot.script_path.as_deref() == Some(path) {
            return boot.script.as_ref().map(|bytes| bytes.to_vec());
        }
        None
    }

    fn selected_index(&self) -> Option<Vec<u8>> {
        let catalog = self.0.read().ok()?;
        let generation = catalog.generations.get(catalog.selected.as_ref()?)?;
        generation
            .files
            .get("index.html")
            .map(|bytes| bytes.to_vec())
    }

    fn selection(&self) -> Result<Option<String>, String> {
        Ok(self
            .0
            .read()
            .map_err(|_| "ui_assets_lock")?
            .selected
            .clone())
    }

    fn resource(&self, relative: &str) -> Option<Vec<u8>> {
        let (id, path) = relative.split_once('/')?;
        if !valid_release_id(id) || !valid_asset_path(path) {
            return None;
        }
        self.0
            .read()
            .ok()?
            .generations
            .get(id)?
            .files
            .get(path)
            .map(|bytes| bytes.to_vec())
    }
}

fn valid_release_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub(super) struct VersionedAssets<R: Runtime> {
    embedded: Box<dyn Assets<R>>,
    control: AssetControl,
}

impl<R: Runtime> VersionedAssets<R> {
    pub fn new(embedded: Box<dyn Assets<R>>, control: AssetControl) -> Self {
        Self { embedded, control }
    }
}

impl<R: Runtime> Assets<R> for VersionedAssets<R> {
    fn setup(&self, app: &tauri::App<R>) {
        self.embedded.setup(app);
    }

    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        let path = key.as_ref();
        if path.starts_with(BOOTSTRAP_PREFIX) {
            return Some(match self.control.bootstrap(path) {
                Some(bytes) => Cow::Owned(bytes),
                None => Cow::Borrowed(
                    b"<!doctype html><title>Seaow Music</title><p>Interface indisponible.</p>",
                ),
            });
        }
        if let Some(relative) = path.strip_prefix(PREFIX) {
            return Some(match self.control.resource(relative) {
                Some(bytes) => Cow::Owned(bytes),
                None => Cow::Borrowed(MISSING_RESOURCE),
            });
        }
        match self.control.selection() {
            Ok(Some(_)) => {
                if path == "/index.html" {
                    return Some(
                        self.control
                            .selected_index()
                            .map(Cow::Owned)
                            .unwrap_or(Cow::Borrowed(MISSING_RESOURCE)),
                    );
                }
                let relative = path.strip_prefix('/').unwrap_or(path);
                if valid_asset_path(relative) && !relative.ends_with(".html") {
                    return Some(Cow::Borrowed(MISSING_RESOURCE));
                }
                // Let Tauri route SPA navigations to this generation's index,
                // never to an embedded file with a similar name.
                None
            }
            Ok(None) => self.embedded.get(key),
            Err(_) => Some(Cow::Borrowed(MISSING_RESOURCE)),
        }
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        // Snapshot Arc references, not every generation's complete byte buffers.
        let mut assets: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        let selected = if let Ok(catalog) = self.control.0.read() {
            for (id, generation) in &catalog.generations {
                for (path, bytes) in &generation.files {
                    assets.insert(format!("{PREFIX}{id}/{path}"), bytes.clone());
                }
            }
            if let Some(selected) = catalog
                .selected
                .as_ref()
                .and_then(|id| catalog.generations.get(id))
            {
                if let Some(bytes) = selected.files.get("index.html") {
                    assets.insert("/index.html".into(), bytes.clone());
                }
            }
            if let Some(boot) = &catalog.bootstrap {
                assets.insert(boot.html_path.clone(), boot.html.clone());
                if let (Some(js_path), Some(js_bytes)) = (&boot.script_path, &boot.script) {
                    assets.insert(js_path.clone(), js_bytes.clone());
                }
            }
            catalog.selected.is_some()
        } else {
            return Box::new(std::iter::empty());
        };
        let embedded = self.embedded.iter().filter(move |(path, _)| {
            !selected && !path.starts_with(PREFIX) && !path.starts_with(BOOTSTRAP_PREFIX)
        });
        Box::new(
            embedded.chain(
                assets
                    .into_iter()
                    .map(|(path, bytes)| (Cow::Owned(path), Cow::Owned(bytes.to_vec()))),
            ),
        )
    }

    fn csp_hashes(&self, html: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        if html.as_ref().starts_with(BOOTSTRAP_PREFIX)
            || html.as_ref().starts_with(PREFIX)
            || html.as_ref() == "/index.html" && self.control.selected_index().is_some()
        {
            // Current Android CSP is null. Future CSP support must authenticate
            // generation-specific hashes instead of borrowing embedded hashes.
            Box::new(std::iter::empty())
        } else {
            self.embedded.csp_hashes(html)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::utils::assets::{phf, EmbeddedAssets};
    use tauri::{Context, Wry};

    fn embedded() -> Box<dyn Assets<Wry>> {
        Box::new(EmbeddedAssets::new(
            phf::Map {
                key: 0,
                disps: &[],
                entries: &[],
            },
            &[],
            phf::Map {
                key: 0,
                disps: &[],
                entries: &[],
            },
        ))
    }

    fn generation(id: &str, text: &str) -> Generation {
        Generation {
            release_id: id.into(),
            files: [
                (
                    "index.html".into(),
                    Arc::from(
                        format!("<script src='/__ui/{id}/app.js'></script>{text}").into_bytes(),
                    ),
                ),
                ("app.js".into(), Arc::from(text.as_bytes())),
            ]
            .into(),
        }
    }

    #[test]
    fn actual_tauri_context_keeps_generation_resources_immutable_across_selection() {
        let control = AssetControl::default();
        control.install(generation("first", "old")).unwrap();
        control.install(generation("second", "new")).unwrap();
        let mut context: Context<Wry> = Context::new(
            Default::default(),
            embedded(),
            None,
            None,
            tauri::PackageInfo {
                name: "ui-provider-test".into(),
                version: "0.0.0".parse().unwrap(),
                authors: "",
                description: "",
                crate_name: "ui_provider_test",
            },
            tauri::Pattern::Brownfield,
            tauri::runtime_authority!(Default::default(), Default::default()),
            None,
        );
        let previous = context.set_assets(embedded());
        context.set_assets(Box::new(VersionedAssets::new(previous, control.clone())));
        control.select(Some("first")).unwrap();
        assert!(context
            .assets()
            .get(&"index.html".into())
            .unwrap()
            .ends_with(b"old"));
        control.select(Some("second")).unwrap();
        assert!(context
            .assets()
            .get(&"index.html".into())
            .unwrap()
            .ends_with(b"new"));
        assert_eq!(
            context
                .assets()
                .get(&"/__ui/first/app.js".into())
                .unwrap()
                .as_ref(),
            b"old"
        );
        assert_eq!(
            context
                .assets()
                .get(&"/__ui/second/app.js".into())
                .unwrap()
                .as_ref(),
            b"new"
        );
    }

    #[test]
    fn missing_or_unsafe_generation_resources_never_become_html_or_another_version() {
        let control = AssetControl::default();
        control.install(generation("first", "old")).unwrap();
        let assets = VersionedAssets::new(embedded(), control);
        for path in [
            "/__ui/first/missing.js",
            "/__ui/second/app.js",
            "/__ui/first/../app.js",
            "/__ui/first/a%2fb.js",
        ] {
            assert_eq!(
                assets.get(&AssetKey::from(path)).unwrap().as_ref(),
                MISSING_RESOURCE,
                "{path}"
            );
        }
    }

    #[test]
    fn a_selected_pack_cannot_mix_in_unversioned_embedded_resources() {
        let control = AssetControl::default();
        control.install(generation("first", "new")).unwrap();
        control.select(Some("first")).unwrap();
        let assets = VersionedAssets::new(embedded(), control);
        for path in [
            "/_app/entry/start.js",
            "/fonts/regular.woff2",
            "/cover.svg",
            "/app.css",
        ] {
            assert_eq!(
                assets.get(&AssetKey::from(path)).unwrap().as_ref(),
                MISSING_RESOURCE,
                "{path}"
            );
        }
        assert!(assets.get(&"library".into()).is_none());
        assert!(assets.get(&"library.html".into()).is_none());
        assert!(assets.get(&"index.html".into()).unwrap().ends_with(b"new"));
    }

    #[test]
    fn duplicate_release_ids_cannot_replace_bytes_and_selection_can_return_to_embedded() {
        let control = AssetControl::default();
        control.install(generation("first", "old")).unwrap();
        control.install(generation("first", "old")).unwrap();
        assert!(control.install(generation("first", "changed")).is_err());
        assert!(control.select(Some("absent")).is_err());
        control.select(Some("first")).unwrap();
        control.select(None).unwrap();
        assert!(control.selected_index().is_none());
        assert_eq!(control.resource("first/app.js").unwrap(), b"old");
    }

    #[test]
    fn catalog_is_bounded_and_evicted_urls_never_point_at_another_generation() {
        let control = AssetControl::default();
        control.install(generation("first", "one")).unwrap();
        control.select(Some("first")).unwrap();
        for (id, text) in [("second", "two"), ("third", "three"), ("fourth", "four")] {
            control.install(generation(id, text)).unwrap();
        }
        assert_eq!(control.0.read().unwrap().generations.len(), 3);
        assert_eq!(control.resource("first/app.js").unwrap(), b"one");
        assert!(control.resource("second/app.js").is_none());
    }

    #[test]
    fn iteration_reports_actual_selected_bytes_and_only_current_bootstrap_challenge() {
        let control = AssetControl::default();
        control.install(generation("first", "one")).unwrap();
        control.select(Some("first")).unwrap();
        let token = "a".repeat(64);
        control.set_bootstrap(&token).unwrap();
        let assets = VersionedAssets::new(embedded(), control.clone());
        let values: BTreeMap<_, _> = assets
            .iter()
            .map(|(path, bytes)| (path.into_owned(), bytes.into_owned()))
            .collect();
        assert!(values["/index.html"].ends_with(b"one"));
        assert_eq!(values["/__ui/first/app.js"], b"one");
        assert!(values[&format!("{BOOTSTRAP_PREFIX}{token}.html")]
            .windows(token.len())
            .any(|bytes| bytes == token.as_bytes()));
        assert!(values[&format!("{BOOTSTRAP_PREFIX}{token}.js")]
            .windows(token.len())
            .any(|bytes| bytes == token.as_bytes()));
        control.set_bootstrap(&"b".repeat(64)).unwrap();
        assert!(control
            .bootstrap(&format!("{BOOTSTRAP_PREFIX}{token}.html"))
            .is_none());
        assert!(control
            .bootstrap(&format!("{BOOTSTRAP_PREFIX}{token}.js"))
            .is_none());
    }
}
