export type MobileUpdateGuidanceKind =
	| 'store' | 'permission' | 'blocked' | 'aborted' | 'integrity'
	| 'storage' | 'incompatible' | 'download' | 'unknown';

export interface MobileUpdateGuidanceInput {
	stage: string;
	errorReason?: string | null;
	installerStatus?: number | null;
}

export interface MobileUpdateGuidance {
	kind: MobileUpdateGuidanceKind | null;
	retry: 'store' | 'manual' | 'redownload' | 'review' | 'none';
}

/** Presentation only. Neither a failed installation nor the phone brand proves Auto Blocker is active. */
export function getUpdateGuidance(input: MobileUpdateGuidanceInput): MobileUpdateGuidance {
	if (input.stage === 'permission') return { kind: 'permission', retry: 'none' };
	// Old diagnostic codes must never turn a new download or a success into a failure.
	if (input.stage !== 'error') return { kind: null, retry: 'none' };
	const reason = typeof input.errorReason === 'string' ? input.errorReason : '';
	const status = typeof input.installerStatus === 'number' && Number.isSafeInteger(input.installerStatus)
		? input.installerStatus : null;

	if (reason === 'store_managed_update') return { kind: 'store', retry: 'store' };
	if (reason === 'checksum_mismatch') return { kind: 'integrity', retry: 'redownload' };
	if (['signature_mismatch', 'package_mismatch', 'invalid_apk', 'invalid_checksum',
		'invalid_url', 'invalid_redirect', 'too_many_redirects', 'invalid_size'].includes(reason)) {
		return { kind: 'integrity', retry: 'review' };
	}
	if (reason === 'version_downgrade') return { kind: 'incompatible', retry: 'review' };
	if (reason === 'storage_unavailable') return { kind: 'storage', retry: 'manual' };
	if (['download_failed', 'http_error', 'incomplete_download'].includes(reason)) {
		return { kind: 'download', retry: 'manual' };
	}
	if (reason === 'permission_unavailable') return { kind: 'permission', retry: 'manual' };
	if (['installation_result_unknown', 'update_interrupted'].includes(reason)) {
		return { kind: 'unknown', retry: 'manual' };
	}

	// PackageInstaller.EXTRA_STATUS, not legacy status codes or translated message matching.
	// https://developer.android.com/reference/android/content/pm/PackageInstaller#STATUS_FAILURE_BLOCKED
	switch (status) {
		case 2: return { kind: 'blocked', retry: 'review' };
		case 3: return { kind: 'aborted', retry: 'manual' };
		case 4: return { kind: 'integrity', retry: 'review' };
		case 5:
		case 7: return { kind: 'incompatible', retry: 'review' };
		case 6: return { kind: 'storage', retry: 'manual' };
	}
	if (reason === 'installation_aborted') return { kind: 'aborted', retry: 'manual' };
	return { kind: 'unknown', retry: 'manual' };
}

export const SAMSUNG_UPDATE_HELP_URL = 'https://www.samsung.com/fr/support/mobile-devices/proteger-votre-appareil-mobile-samsung-galaxy-avec-le-bloqueur-automatique-de-samsung/';

interface GuidanceText { readonly title: string; readonly hint: string }
export interface MobileUpdateCopy {
	readonly helpTitle: string;
	readonly helpBody: string;
	readonly permissionHint: string;
	readonly confirmationHint: string;
	readonly samsungTitle: string;
	readonly samsungBody: string;
	readonly samsungAction: string;
	readonly storeBannerTitle: string;
	readonly storeBannerBody: (storeName: string) => string;
	readonly openStoreAction: (storeName: string) => string;
	readonly storeFallbackHint: string;
	readonly closeAction: string;
	readonly reviewAction: string;
	readonly redownloadAction: string;
	readonly manualRetryAction: string;
	readonly guidance: Readonly<Record<MobileUpdateGuidanceKind, GuidanceText>>;
}

const copies: Record<'fr' | 'en', MobileUpdateCopy> = {
	fr: {
		helpTitle: 'Installation et protections du téléphone',
		helpBody: 'Les mises à jour d’interface signées (Minisign + SHA-256) s’appliquent directement dans Seaow Music sans réinstaller l’APK ni solliciter le Bloqueur automatique. Une réinstallation APK n’est demandée que lors des rares évolutions natives Android.',
		permissionHint: 'Android demande l’autorisation pour Seaow Music d’installer cette mise à jour. Consultez la demande système, puis revenez ici. Cette autorisation est distincte de Play Protect et des protections générales du téléphone.',
		confirmationHint: 'Appuyez sur Continuer pour afficher la demande Android, puis lisez le message système. Si l’installation est refusée, consultez le motif avant de réessayer. Fermer cet écran ne confirme pas l’installation.',
		samsungTitle: 'Sur un téléphone Samsung',
		samsungBody: 'Le Bloqueur automatique peut empêcher l’installation d’APK directs hors magasin autorisé. L’app ne peut ni confirmer son activation ni lever cette restriction. Les mises à jour d’interface signées s’appliquent directement dans Seaow Music sans réinstaller l’APK ; pour une mise à jour native bloquée, conservez vos protections actives ou consultez la documentation officielle Samsung.',
		samsungAction: 'Consulter l’aide Samsung',
		storeBannerTitle: 'Mise à jour gérée par le store autorisé',
		storeBannerBody: (storeName: string) => `Cette version de Seaow Music est mise à jour en toute sécurité via ${storeName}, sans jamais désactiver le Bloqueur automatique ni installer d’APK externe.`,
		openStoreAction: (storeName: string) => `Mettre à jour via ${storeName}`,
		storeFallbackHint: 'Les mises à jour d’interface signées continuent de s’installer directement dans l’application.',
		closeAction: 'Fermer et garder ma version',
		reviewAction: 'Réessayer après vérification',
		redownloadAction: 'Télécharger à nouveau',
		manualRetryAction: 'Réessayer',
		guidance: {
			store: {
				title: 'Mise à jour via le store autorisé',
				hint: 'Cette édition est gérée par Galaxy Store ou Google Play. Ouvrez la fiche de Seaow Music sur votre store pour installer la mise à jour native en conservant toutes vos protections.'
			},
			permission: {
				title: 'Autorisation Android à vérifier',
				hint: 'La demande d’autorisation n’a pas pu être ouverte ou complétée. Consultez le message Android avant de réessayer ; ne modifiez pas les protections générales pour une simple demande d’autorisation.'
			},
			blocked: {
				title: 'Installation bloquée par Android',
				hint: 'Le téléphone a refusé l’installation de l’APK natif. Conservez vos protections activées : les mises à jour d’interface signées continuent de s’installer directement dans l’application, et vous pouvez conserver votre version actuelle ou installer la mise à jour native par câble USB (ADB).'
			},
			aborted: {
				title: 'Installation interrompue',
				hint: 'Android a interrompu l’installation. Le motif n’est pas confirmé : il peut s’agir d’une annulation ou d’une restriction. Consultez le message du téléphone ou les détails avant une nouvelle tentative.'
			},
			integrity: {
				title: 'La mise à jour n’a pas passé les vérifications',
				hint: 'Le fichier ou les informations de cette mise à jour ne correspondent pas à ce qui est attendu. L’installation a été arrêtée. Si le problème persiste, conservez votre version et consultez le rapport de dépannage.'
			},
			storage: {
				title: 'Stockage indisponible pour la mise à jour',
				hint: 'Vérifiez l’espace libre et la disponibilité du stockage du téléphone, puis réessayez.'
			},
			incompatible: {
				title: 'Mise à jour incompatible',
				hint: 'Android ou l’app a refusé cette version parce qu’elle ne correspond pas à l’appareil ou à l’installation actuelle. Gardez votre version et consultez le rapport de dépannage. Ne désinstallez pas l’app et ne désactivez pas vos protections pour forcer cette mise à jour.'
			},
			download: {
				title: 'Téléchargement non terminé',
				hint: 'La mise à jour n’a pas pu être entièrement téléchargée. Vérifiez votre connexion, puis réessayez.'
			},
			unknown: {
				title: 'Installation non confirmée',
				hint: 'L’app ne dispose pas d’un résultat permettant de confirmer l’installation. Fermez cet écran, vérifiez la version dans les paramètres et consultez les détails ou le rapport avant une nouvelle tentative. Ne modifiez pas vos protections sans motif identifié.'
			}
		}
	},
	en: {
		helpTitle: 'Installation and phone protection',
		helpBody: 'Signed interface updates (Minisign + SHA-256) apply directly inside Seaow Music without reinstalling the APK or triggering Auto Blocker. An APK reinstall is only needed for rare native Android updates.',
		permissionHint: 'Android requests permission for Seaow Music to install this update. Read the system prompt, then return here. This permission is separate from Play Protect and your phone’s general protection settings.',
		confirmationHint: 'Tap Continue to show the Android prompt, then read the system message. If installation is refused, check the reason before trying again. Closing this screen does not confirm installation.',
		samsungTitle: 'On a Samsung phone',
		samsungBody: 'Auto Blocker may prevent installing direct APKs outside authorized stores. This app cannot confirm whether it is enabled or override this restriction. Signed interface updates apply directly inside Seaow Music without reinstalling the APK; if a rare native update is blocked, keep your protections enabled or review Samsung’s official documentation.',
		samsungAction: 'Read Samsung’s help',
		storeBannerTitle: 'Managed by authorized app store',
		storeBannerBody: (storeName: string) => `This edition of Seaow Music updates securely through ${storeName}, without ever disabling Auto Blocker or sideloading external APKs.`,
		openStoreAction: (storeName: string) => `Update via ${storeName}`,
		storeFallbackHint: 'Signed interface updates continue to install directly inside the app.',
		closeAction: 'Close and keep my version',
		reviewAction: 'Try again after checking',
		redownloadAction: 'Download again',
		manualRetryAction: 'Try again',
		guidance: {
			store: {
				title: 'Update via authorized store',
				hint: 'This edition is managed by Galaxy Store or Google Play. Open Seaow Music in your store to install the native update while keeping all protections enabled.'
			},
			permission: {
				title: 'Check the Android permission',
				hint: 'The permission prompt could not be opened or completed. Read Android’s message before trying again; do not change general protection settings for a permission request.'
			},
			blocked: {
				title: 'Installation blocked by Android',
				hint: 'Your phone refused direct native APK installation. Keep your protections enabled: signed in-app interface updates continue working without reinstalling the APK, and you can keep your current version or install rare native updates over USB (ADB).'
			},
			aborted: {
				title: 'Installation interrupted',
				hint: 'Android interrupted installation. The reason is unconfirmed: it may be a cancellation or a restriction. Read the phone’s message or the details before another attempt.'
			},
			integrity: {
				title: 'The update did not pass verification',
				hint: 'The update file or information does not match what was expected. Installation was stopped. If this persists, keep your version and check the troubleshooting report.'
			},
			storage: {
				title: 'Storage unavailable for the update',
				hint: 'Check free space and whether your phone’s storage is available, then try again.'
			},
			incompatible: {
				title: 'Incompatible update',
				hint: 'Android or the app refused this version because it does not match your device or current installation. Keep your version and check the troubleshooting report. Do not uninstall the app or disable protection to force this update.'
			},
			download: {
				title: 'Download incomplete',
				hint: 'The update could not be fully downloaded. Check your connection, then try again.'
			},
			unknown: {
				title: 'Installation not confirmed',
				hint: 'The app has no result confirming installation. Close this screen, check the version in settings, and read the details or report before another attempt. Do not change protection settings without an identified reason.'
			}
		}
	}
};

/** Mobile-only copy avoids changing Desktop update messages or shared dictionaries. */
export function getMobileUpdateCopy(locale: string): MobileUpdateCopy {
	return copies[/^fr(?:-|$)/i.test(locale) ? 'fr' : 'en'];
}
