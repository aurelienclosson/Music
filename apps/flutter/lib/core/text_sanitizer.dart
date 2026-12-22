// Unicode whitespace sanitizer, raw collection ID detector, and display-text
// helpers isolated inside `lib/core/`.

/// Replaces typographic/non-breaking Unicode spaces with regular ASCII `' '`
/// and strips zero-width format characters and BOM so static fonts never render
/// missing-glyph tofu boxes.
String sanitizeDisplayText(String input) {
  if (input.isEmpty) {
    return input;
  }
  var needsChange = false;
  for (var i = 0; i < input.length; i++) {
    final unit = input.codeUnitAt(i);
    if (_isTofuSpaceCodeUnit(unit) || _isZeroWidthCodeUnit(unit)) {
      needsChange = true;
      break;
    }
  }
  if (!needsChange) {
    return input;
  }

  final buffer = StringBuffer();
  for (var i = 0; i < input.length; i++) {
    final unit = input.codeUnitAt(i);
    if (_isTofuSpaceCodeUnit(unit)) {
      buffer.writeCharCode(0x20);
    } else if (!_isZeroWidthCodeUnit(unit)) {
      buffer.writeCharCode(unit);
    }
  }
  return buffer.toString();
}

/// Sanitizes a nullable display string while preserving `null`.
String? sanitizeNullableDisplayText(String? input) {
  if (input == null) {
    return null;
  }
  return sanitizeDisplayText(input);
}

const Set<String> _placeholderDescriptions = <String>{
  'description',
  'ajouter une description',
  'ajoutez une description',
  'add a description',
  'add description',
  'aucune description',
  'no description',
  'pas de description',
  'saisissez une description',
  'saisir une description',
  'enter a description',
  'enter description',
  'modifier la description',
  'edit description',
  'cliquez pour ajouter une description',
  'click to add a description',
  'tapez une description',
  'type a description',
  'ecrire une description',
  'write a description',
  'description de la playlist',
  'playlist description',
  'ajouter une description a la playlist',
  'add a playlist description',
};

/// Filters out YouTube Music edit-field placeholder prompts (`"Description"`,
/// `"Ajouter une description"`, `"Add a description"`, `"Aucune description"`)
/// and SEO microformat boilerplate so empty collections show no fake blurb.
String sanitizeCollectionDescription(String? raw) {
  final trimmed = sanitizeDisplayText(raw ?? '').trim();
  if (trimmed.isEmpty) {
    return '';
  }
  final lower = trimmed
      .toLowerCase()
      .replaceAll('é', 'e')
      .replaceAll('è', 'e')
      .replaceAll('ê', 'e')
      .replaceAll('à', 'a')
      .replaceAll('’', "'");
  final stripped = lower.replaceAll(RegExp(r'^[\s.…:\-]+|[\s.…:\-]+$'), '');
  if (_placeholderDescriptions.contains(stripped)) {
    return '';
  }
  if (lower.startsWith('with the youtube music app') ||
      lower.startsWith("avec l'application youtube music") ||
      lower.startsWith('profitez des videos et de la musique que vous aimez') ||
      lower.startsWith('enjoy the videos and music you love') ||
      lower.startsWith('partagez vos videos avec vos amis') ||
      lower.startsWith('share your videos with friends') ||
      (lower.startsWith('ecoutez ') && lower.contains(' sur youtube music')) ||
      (lower.startsWith('listen to ') && lower.contains(' on youtube music'))) {
    return '';
  }
  return trimmed;
}

bool _isTofuSpaceCodeUnit(int unit) {
  return unit == 0x00A0 ||
      unit == 0x202F ||
      (unit >= 0x2002 && unit <= 0x200A);
}

bool _isZeroWidthCodeUnit(int unit) {
  return unit == 0x200B ||
      unit == 0x200C ||
      unit == 0x200D ||
      unit == 0xFEFF;
}

/// Strips repeated leading `'VL'` prefixes from a collection browse ID.
String stripVlPrefix(String id) {
  var current = id.trim();
  while (current.startsWith('VL') && current.length > 2) {
    current = current.substring(2);
  }
  return current;
}

/// Normalizes a collection identifier by trimming and removing repeated `'VL'`.
String normalizeCollectionId(String id) => stripVlPrefix(id);

/// Returns `true` when [candidate] is empty or looks like a raw opaque YouTube
/// collection/playlist/album/mix ID rather than a human title.
///
/// Mirrors `core/src/offline/title.rs` 1:1 so real album/playlist titles such
/// as `"PLANET HER"`, `"PLASTIC BEACH"`, `"PLayer One"`, `"PLAYLIST 2026"`,
/// `"RDV au soleil"`, and `"LL Cool J Hits"` return `false`.
bool isRawCollectionId(String candidate, {String? targetId}) {
  final trimmed = candidate.trim();
  if (trimmed.isEmpty) {
    return true;
  }

  final bare = stripVlPrefix(trimmed);
  if (!_isValidYtId(bare)) {
    return false;
  }

  if (targetId != null && targetId.trim().isNotEmpty) {
    final bareTarget = stripVlPrefix(targetId.trim());
    if (bare == bareTarget && _looksLikeCollectionId(bare)) {
      return true;
    }
  }

  if (!_looksLikeCollectionId(bare) || bare.length < 10) {
    return false;
  }

  if (bare.startsWith('MPREb_')) {
    return true;
  }

  final rest = _stripCollectionPrefix(bare);
  if (rest == null || rest.isEmpty) {
    return false;
  }
  return _hasIdEntropy(rest);
}

/// Selects the safest non-raw human display title for a collection detail view.
///
/// Priority:
/// 1. [headerTitle] if non-empty and not a raw ID
/// 2. [knownTitle] (seed from shelf/card) if non-empty and not a raw ID
/// 3. [cachedTitle] (from library/cache) if non-empty and not a raw ID
/// 4. Localized kind fallback (`Playlist` / `Album` / `Podcast`).
String resolveSafeCollectionTitle({
  String? headerTitle,
  String? knownTitle,
  String? cachedTitle,
  required String kind,
  String? targetId,
  required String fallbackPlaylist,
  required String fallbackAlbum,
  required String fallbackPodcast,
}) {
  final candidates = <String?>[headerTitle, knownTitle, cachedTitle];
  for (final raw in candidates) {
    if (raw == null) {
      continue;
    }
    final clean = sanitizeDisplayText(raw).trim();
    if (clean.isNotEmpty && !isRawCollectionId(clean, targetId: targetId)) {
      return clean;
    }
  }
  switch (kind.trim().toLowerCase()) {
    case 'album':
      return fallbackAlbum;
    case 'podcast':
      return fallbackPodcast;
    default:
      return fallbackPlaylist;
  }
}

/// Deterministic warm hue (`0..359`) for an item identifier.
int stableHueForId(String id) {
  var hash = 2166136261;
  for (var i = 0; i < id.length; i++) {
    hash ^= id.codeUnitAt(i);
    hash = (hash * 16777619) & 0xFFFFFFFF;
  }
  return hash % 360;
}

/// Extracts up to two uppercase initials for account avatars.
String computeInitials(String? name) {
  final clean = sanitizeDisplayText(name ?? '').trim();
  if (clean.isEmpty) {
    return '?';
  }
  final parts = clean
      .split(RegExp(r'\s+'))
      .where((part) => part.isNotEmpty)
      .toList();
  if (parts.isEmpty) {
    return '?';
  }
  if (parts.length == 1) {
    return parts.first.substring(0, 1).toUpperCase();
  }
  return (parts.first.substring(0, 1) + parts.last.substring(0, 1))
      .toUpperCase();
}

/// Extracts the first display name token for `"Bonjour, <Prénom>"`.
String extractFirstName(String? fullName) {
  final clean = sanitizeDisplayText(fullName ?? '').trim();
  if (clean.isEmpty) {
    return '';
  }
  final spaceIdx = clean.indexOf(' ');
  return spaceIdx == -1 ? clean : clean.substring(0, spaceIdx);
}

bool _isValidYtId(String value) {
  if (value.isEmpty || value.length > 128) {
    return false;
  }
  for (var i = 0; i < value.length; i++) {
    final c = value.codeUnitAt(i);
    final isAlphaNum =
        (c >= 0x30 && c <= 0x39) ||
        (c >= 0x41 && c <= 0x5A) ||
        (c >= 0x61 && c <= 0x7A);
    if (!isAlphaNum && c != 0x5F && c != 0x2D) {
      return false;
    }
  }
  return true;
}

bool _looksLikeCollectionId(String bare) {
  if (bare == 'LM' || bare == 'SE') {
    return true;
  }
  return bare.startsWith('PL') ||
      bare.startsWith('OLAK') ||
      bare.startsWith('RD') ||
      bare.startsWith('UU') ||
      bare.startsWith('LL') ||
      bare.startsWith('MPREb_') ||
      bare.startsWith('MPSP');
}

String? _stripCollectionPrefix(String bare) {
  const prefixes = <String>['OLAK', 'MPSP', 'PL', 'RD', 'UU', 'LL'];
  for (final prefix in prefixes) {
    if (bare.startsWith(prefix)) {
      return bare.substring(prefix.length);
    }
  }
  return null;
}

bool _hasIdEntropy(String rest) {
  var hasUpper = false;
  var hasLower = false;
  for (var i = 0; i < rest.length; i++) {
    final c = rest.codeUnitAt(i);
    if ((c >= 0x30 && c <= 0x39) || c == 0x5F || c == 0x2D) {
      return true;
    }
    if (c >= 0x41 && c <= 0x5A) {
      hasUpper = true;
    } else if (c >= 0x61 && c <= 0x7A) {
      hasLower = true;
    }
  }
  return hasUpper && hasLower;
}
