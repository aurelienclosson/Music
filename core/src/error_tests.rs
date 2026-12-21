//! Unit tests for the zero-jargon consumer error boundary (`CoreError`).

use super::*;
use crate::ffi::FfiCoreError;

fn assert_zero_jargon(msg: &str) {
    assert!(!msg.trim().is_empty(), "error message must not be empty");
    assert!(
        !contains_jargon_or_sentinel(msg),
        "consumer error leaked technical jargon or path: {msg:?}"
    );
}

#[test]
fn every_core_and_ffi_error_variant_produces_zero_jargon_consumer_copy() {
    let samples: Vec<String> = vec![
        AuthError::SignInRequired.to_string(),
        AuthError::PremiumRequired.to_string(),
        AuthError::InvalidCredentials("SAPISID missing".into()).to_string(),
        AuthError::AuthRejected.to_string(),
        AuthError::Network("tokio dns timeout".into()).to_string(),
        AccountGuardError::InvalidCredentials("cookie".into()).to_string(),
        AccountGuardError::VerificationFailed("401".into()).to_string(),
        AccountGuardError::InvalidVerifiedProfile("account_id").to_string(),
        AccountGuardError::StaleEpoch { expected: 1, actual: 2 }.to_string(),
        AccountGuardError::Io("/tmp/Seaow/Music/identity.json permission denied".into())
            .to_string(),
        LastFmError::InvalidParams("api_sig".into()).to_string(),
        LastFmError::MissingCredentials("api_key").to_string(),
        LastFmError::Api {
            code: 4,
            message: "Invalid authentication token".into(),
            transient: false,
        }
        .to_string(),
        LastFmError::HttpStatus(503).to_string(),
        LastFmError::Network("broken pipe".into()).to_string(),
        LastFmError::InvalidResponse("EOF at line 1".into()).to_string(),
        TogetherCryptoError::InvalidRoomId("r".into()).to_string(),
        TogetherCryptoError::InvalidSenderId("s".into()).to_string(),
        TogetherCryptoError::InvalidRoomCode.to_string(),
        TogetherCryptoError::InvalidRelayOrigin("ws://evil".into()).to_string(),
        TogetherCryptoError::InvalidKeyMaterial("hkdf").to_string(),
        TogetherCryptoError::InvalidSequence {
            sender_id: "p".into(),
            seq: 1,
            last_seen: Some(1),
        }
        .to_string(),
        TogetherCryptoError::MalformedEnvelope("magic").to_string(),
        TogetherCryptoError::FrameTooLarge {
            len: 70000,
            max: 65536,
        }
        .to_string(),
        TogetherCryptoError::AuthenticationFailed.to_string(),
        TogetherCryptoError::InvalidPayload("json".into()).to_string(),
        TogetherCryptoError::RngFailure.to_string(),
        ConnectProtocolError::InvalidIdentifier("id".into()).to_string(),
        ConnectProtocolError::EmptyDeviceName.to_string(),
        ConnectProtocolError::InvalidCommand {
            command: "x".into(),
            reason: "y".into(),
        }
        .to_string(),
        ConnectProtocolError::UnknownPeer("p".into()).to_string(),
        ConnectProtocolError::PeerOffline("p".into()).to_string(),
        ConnectProtocolError::Json("eof".into()).to_string(),
        ConnectTransportError::InvalidInput("tok".into()).to_string(),
        ConnectTransportError::Unauthorized.to_string(),
        ConnectTransportError::RateLimited {
            retry_after_secs: 5,
        }
        .to_string(),
        ConnectTransportError::HttpStatus {
            status: 502,
            error: "bad_gateway".into(),
        }
        .to_string(),
        ConnectTransportError::Network("websocket".into()).to_string(),
        ConnectTransportError::Json("json".into()).to_string(),
        CdpLoginError::Cancelled.to_string(),
        CdpLoginError::BrowserClosed.to_string(),
        CdpLoginError::Timeout.to_string(),
        CdpLoginError::Protocol("cdp ws".into()).to_string(),
        SolverError::EngineDisabled.to_string(),
        SolverError::InvalidInput("js".into()).to_string(),
        SolverError::UnknownPlayer("p1".into()).to_string(),
        SolverError::InvalidPlayerScript("oxc".into()).to_string(),
        SolverError::MissingChallengeFunction {
            player_id: "p1".into(),
            kind: "sig",
        }
        .to_string(),
        SolverError::ExecutionFailed {
            kind: "n",
            reason: "rquickjs".into(),
        }
        .to_string(),
    ];

    for msg in &samples {
        assert_zero_jargon(msg);
    }

    let raw_inputs = [
        "WEB_REMIX: signed out; ANDROID_VR: signed out",
        "chunk_authentication_failed",
        "account_mismatch",
        "service_unavailable",
        "page_unavailable",
        "blocked_stream_host",
        "in-process JavaScript challenge solver (`rquickjs` / `oxc`) failed",
        "AES-256-GCM / ChaCha20-Poly1305 .seao v2 failure at /home/user/.local/share/Seaow/Music/offline/abc.seao",
        "I/O failure at C:\\Users\\Alice\\AppData\\Local\\Seaow\\Music\\taste.json",
    ];
    for raw in raw_inputs {
        let core_err = CoreError::from_raw_message(raw);
        assert_zero_jargon(core_err.message());
        assert_zero_jargon(&core_err.user_message("en"));
        assert_zero_jargon(&core_err.user_message("fr"));
        let ffi_err = FfiCoreError::from(core_err);
        assert_zero_jargon(&ffi_err.to_string());
    }

    let unavailable = CoreError::from_raw_message("page_unavailable");
    assert_eq!(unavailable.kind(), CoreErrorKind::ServiceUnavailable);
    assert_eq!(
        unavailable.user_message("en"),
        "This content is unavailable right now."
    );
    assert_eq!(
        unavailable.user_message("fr"),
        "Ce contenu est indisponible pour le moment."
    );
}

#[test]
fn lastfm_error_codes_map_to_localized_consumer_messages() {
    let bad_login = CoreError::from(LastFmError::Api {
        code: 4,
        message: "Authentication Failed".into(),
        transient: false,
    });
    assert_eq!(bad_login.kind(), CoreErrorKind::InvalidCredentials);
    assert_eq!(
        bad_login.user_message("fr"),
        "Identifiants Last.fm incorrects."
    );
    assert_eq!(
        bad_login.user_message("en"),
        "Incorrect Last.fm username or password."
    );
}

#[test]
fn storage_os_errors_corrupted_containers_and_page_unavailable_are_idempotent_and_zero_jargon() {
    for corrupt in [
        "invalid_magic",
        "invalid_payload_length",
        "failed to fill whole buffer",
        "unexpected end of file",
        "This downloaded track could not be opened. Please download it again.",
    ] {
        let err = CoreError::from_raw_message(corrupt);
        assert_eq!(err.kind(), CoreErrorKind::Storage, "input={corrupt:?}");
        assert_eq!(
            err.user_message("en"),
            "This downloaded track could not be opened. Please download it again."
        );
        assert_eq!(
            err.user_message("fr"),
            "Impossible d'ouvrir ce titre hors ligne. Veuillez le retélécharger."
        );
        assert!(matches!(
            FfiCoreError::from(err),
            FfiCoreError::Runtime { .. }
        ));
    }

    for io_raw in [
        "No such file or directory (os error 2)",
        "Permission denied (os error 13)",
        "taste profile write failed: Is a directory (os error 21)",
        "taste profile removal failed: Is a directory (os error 21)",
        "Read-only file system (os error 30)",
        "No space left on device (os error 28)",
        "The system cannot find the file specified. (os error 2)",
        "Access is denied. (os error 5)",
        "Unable to access saved files on this device.",
    ] {
        let err = CoreError::from_raw_message(io_raw);
        assert_eq!(err.kind(), CoreErrorKind::Storage, "input={io_raw:?}");
        assert_eq!(
            err.user_message("en"),
            "Unable to access saved files on this device."
        );
        assert_eq!(
            err.user_message("fr"),
            "Impossible d'accéder aux fichiers enregistrés sur cet appareil."
        );
        assert_zero_jargon(&err.user_message("en"));
        assert_zero_jargon(&err.user_message("fr"));
    }

    let cleaned = CoreError::from_raw_message("This content is unavailable right now.");
    assert_eq!(cleaned.kind(), CoreErrorKind::ServiceUnavailable);
    assert_eq!(
        friendly_error_message("This content is unavailable right now.", "fr"),
        "Ce contenu est indisponible pour le moment."
    );
}

#[test]
fn desktop_auth_and_updater_errors_translate_cleanly_with_zero_jargon() {
    let cases = [
        (
            CoreError::InvalidInput("This feature is not available on this device.".into()),
            "Cette fonctionnalité n'est pas disponible sur cet appareil.",
        ),
        (
            CoreError::InvalidInput("Sign-in was cancelled.".into()),
            "La connexion a été annulée.",
        ),
        (
            CoreError::InvalidInput(
                "Sign-in window was closed before completing sign-in.".into(),
            ),
            "La fenêtre de connexion a été fermée avant la fin.",
        ),
        (
            CoreError::InvalidInput("No ready update is available to install.".into()),
            "Aucune mise à jour prête à être installée.",
        ),
        (
            CoreError::ServiceUnavailable(
                "No compatible web browser was found on this computer.".into(),
            ),
            "Aucun navigateur compatible n'a été détecté sur cet appareil.",
        ),
        (
            CoreError::ServiceUnavailable(
                "Unable to complete sign-in with your browser. Please try again.".into(),
            ),
            "Impossible de finaliser la connexion avec votre navigateur. Veuillez réessayer.",
        ),
        (
            CoreError::ServiceUnavailable(
                "Unable to verify the update. Please try again later.".into(),
            ),
            "Impossible de vérifier la mise à jour. Veuillez réessayer plus tard.",
        ),
        (
            CoreError::ServiceUnavailable("Unable to start the update installer.".into()),
            "Impossible de lancer l'installation de la mise à jour.",
        ),
        (
            CoreError::Network("Sign-in timed out. Please try again.".into()),
            "La connexion a expiré. Veuillez réessayer.",
        ),
        (
            CoreError::Network(
                "Unable to check for updates. Check your internet connection.".into(),
            ),
            "Impossible de vérifier les mises à jour. Vérifiez votre connexion internet.",
        ),
    ];

    for (err, expected_fr) in cases {
        let en = err.user_message("en");
        let fr = err.user_message("fr");
        assert_eq!(fr, expected_fr);
        assert_ne!(en, fr);
        assert_zero_jargon(&en);
        assert_zero_jargon(&fr);
    }
}
