/// Finite-checked, type-safe JSON parsing helpers preventing `_TypeError` and
/// `UnsupportedError` on malformed, partial, or non-finite payloads.
int parseInt(Object? raw, {int fallback = 0, int? min, int? max}) {
  final value = parseNullableInt(raw) ?? fallback;
  return _clampInt(value, min: min, max: max);
}

int? parseNullableInt(Object? raw) {
  if (raw is int) {
    return raw;
  }
  if (raw is num && raw.isFinite) {
    return raw.toInt();
  }
  return null;
}

int parseRoundedInt(Object? raw, {int fallback = 0, int? min, int? max}) {
  final value = parseNullableRoundedInt(raw) ?? fallback;
  return _clampInt(value, min: min, max: max);
}

int? parseNullableRoundedInt(Object? raw) {
  if (raw is int) {
    return raw;
  }
  if (raw is num && raw.isFinite) {
    return raw.round();
  }
  return null;
}

double parseDouble(
  Object? raw, {
  double fallback = 0.0,
  double? min,
  double? max,
}) {
  final value = parseNullableDouble(raw) ?? fallback;
  if (min != null && max != null) {
    return value.clamp(min, max);
  }
  if (min != null && value < min) {
    return min;
  }
  if (max != null && value > max) {
    return max;
  }
  return value;
}

double? parseNullableDouble(Object? raw) {
  if (raw is num && raw.isFinite) {
    return raw.toDouble();
  }
  return null;
}

bool parseBool(Object? raw, {bool fallback = false}) {
  if (raw is bool) {
    return raw;
  }
  return fallback;
}

String parseString(Object? raw, {String fallback = ''}) {
  if (raw == null) {
    return fallback;
  }
  return raw.toString();
}

String? parseNullableString(Object? raw) {
  if (raw == null) {
    return null;
  }
  final trimmed = raw.toString().trim();
  return trimmed.isEmpty ? null : trimmed;
}

Map<String, dynamic>? parseMap(Object? raw) {
  if (raw is Map<String, dynamic>) {
    return raw;
  }
  if (raw is Map) {
    final result = <String, dynamic>{};
    raw.forEach((Object? key, Object? value) {
      if (key != null) {
        result[key.toString()] = value;
      }
    });
    return result;
  }
  return null;
}

List<dynamic> parseList(Object? raw) {
  if (raw is List<dynamic>) {
    return raw;
  }
  return const <dynamic>[];
}

int _clampInt(int value, {int? min, int? max}) {
  if (min != null && max != null) {
    return value.clamp(min, max);
  }
  if (min != null && value < min) {
    return min;
  }
  if (max != null && value > max) {
    return max;
  }
  return value;
}
