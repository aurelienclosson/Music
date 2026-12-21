import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import 'json_parsers.dart';

/// Unified OTA update lifecycle stages for Android and Desktop.
enum UpdateStage {
  idle('idle'),
  checking('checking'),
  available('available'),
  preparing('preparing'),
  downloading('downloading'),
  ready('ready'),
  permission('permission'),
  confirmation('confirmation'),
  installing('installing'),
  completed('completed'),
  error('error'),
  cancelled('cancelled');

  const UpdateStage(this.wireValue);

  final String wireValue;

  static UpdateStage parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'checking':
        return UpdateStage.checking;
      case 'available':
        return UpdateStage.available;
      case 'preparing':
        return UpdateStage.preparing;
      case 'downloading':
        return UpdateStage.downloading;
      case 'ready':
      case 'staged':
        return UpdateStage.ready;
      case 'permission':
        return UpdateStage.permission;
      case 'confirmation':
        return UpdateStage.confirmation;
      case 'installing':
        return UpdateStage.installing;
      case 'completed':
        return UpdateStage.completed;
      case 'error':
      case 'failed':
        return UpdateStage.error;
      case 'cancelled':
      case 'canceled':
        return UpdateStage.cancelled;
      default:
        return UpdateStage.idle;
    }
  }
}

/// Unified OTA update state shared by Android `AndroidUpdateController` and
/// Desktop `desktop_update_*` operations.
@immutable
class UpdateState {
  const UpdateState({
    this.stage = UpdateStage.idle,
    this.percent = 0,
    this.gotBytes = 0,
    this.totalBytes = 0,
    this.reason,
    this.canCancel = false,
    this.checking = false,
    this.upToDate = false,
    this.availableVersion,
    this.availableVersionCode,
    this.releaseNotes = '',
    this.distributionFlavor = 'direct',
    this.isStoreManaged = false,
    this.storeDisplayName = '',
  });

  factory UpdateState.fromJson(Map<String, dynamic> json) {
    final stageRaw = json['stage'] ?? json['status'];
    final availMap = parseMap(json['availableUpdate']);

    final versionRaw =
        (json['availableVersion'] ??
                availMap?['versionName'] ??
                json['version'])
            ?.toString()
            .trim();
    final versionCodeRaw =
        json['availableVersionCode'] ?? availMap?['versionCode'];
    final notesRaw =
        (json['releaseNotes'] ?? availMap?['releaseNotes'] ?? '').toString();
    final reasonRaw = sanitizeNullableDisplayText(
      json['reason']?.toString(),
    )?.trim();
    final flavor = (json['distributionFlavor']?.toString() ?? 'direct')
        .trim()
        .toLowerCase();
    final isStore = parseBool(json['isStoreManaged']) || flavor == 'store';

    return UpdateState(
      stage: UpdateStage.parse(stageRaw?.toString()),
      percent: parseRoundedInt(json['percent'], fallback: 0, min: 0, max: 100),
      gotBytes: parseInt(json['gotBytes'], fallback: 0, min: 0),
      totalBytes: parseInt(json['totalBytes'], fallback: 0, min: 0),
      reason: reasonRaw == null || reasonRaw.isEmpty ? null : reasonRaw,
      canCancel: parseBool(json['canCancel']),
      checking: parseBool(json['checking']),
      upToDate: parseBool(json['upToDate']),
      availableVersion: versionRaw == null || versionRaw.isEmpty
          ? null
          : versionRaw,
      availableVersionCode: parseNullableInt(versionCodeRaw),
      releaseNotes: sanitizeDisplayText(notesRaw).trim(),
      distributionFlavor: flavor.isEmpty ? 'direct' : flavor,
      isStoreManaged: isStore,
      storeDisplayName: sanitizeDisplayText(
        parseString(json['storeDisplayName']),
      ).trim(),
    );
  }

  final UpdateStage stage;
  final int percent;
  final int gotBytes;
  final int totalBytes;
  final String? reason;
  final bool canCancel;
  final bool checking;
  final bool upToDate;
  final String? availableVersion;
  final int? availableVersionCode;
  final String releaseNotes;
  final String distributionFlavor;
  final bool isStoreManaged;
  final String storeDisplayName;

  /// Mirrors `AndroidUpdatePolicy.canStart`: `'available'`, `'ready'`, and
  /// `'permission'` allow 1-click user-triggered download/install.
  bool get canStart =>
      !isStoreManaged &&
      (stage == UpdateStage.available ||
          stage == UpdateStage.ready ||
          stage == UpdateStage.permission);

  bool get isBusy =>
      checking ||
      stage == UpdateStage.checking ||
      stage == UpdateStage.preparing ||
      stage == UpdateStage.downloading ||
      stage == UpdateStage.installing;

  bool get isVisibleBanner =>
      !isStoreManaged &&
      (stage == UpdateStage.available ||
          stage == UpdateStage.preparing ||
          stage == UpdateStage.downloading ||
          stage == UpdateStage.ready ||
          stage == UpdateStage.permission ||
          stage == UpdateStage.confirmation ||
          stage == UpdateStage.installing);

  UpdateState copyWith({
    UpdateStage? stage,
    int? percent,
    int? gotBytes,
    int? totalBytes,
    String? reason,
    bool clearReason = false,
    bool? canCancel,
    bool? checking,
    bool? upToDate,
    String? availableVersion,
    int? availableVersionCode,
    String? releaseNotes,
    String? distributionFlavor,
    bool? isStoreManaged,
    String? storeDisplayName,
  }) {
    return UpdateState(
      stage: stage ?? this.stage,
      percent: (percent ?? this.percent).clamp(0, 100),
      gotBytes: gotBytes ?? this.gotBytes,
      totalBytes: totalBytes ?? this.totalBytes,
      reason: clearReason ? null : (reason ?? this.reason),
      canCancel: canCancel ?? this.canCancel,
      checking: checking ?? this.checking,
      upToDate: upToDate ?? this.upToDate,
      availableVersion: availableVersion ?? this.availableVersion,
      availableVersionCode: availableVersionCode ?? this.availableVersionCode,
      releaseNotes: releaseNotes ?? this.releaseNotes,
      distributionFlavor: distributionFlavor ?? this.distributionFlavor,
      isStoreManaged: isStoreManaged ?? this.isStoreManaged,
      storeDisplayName: storeDisplayName ?? this.storeDisplayName,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'stage': stage.wireValue,
    'percent': percent,
    'gotBytes': gotBytes,
    'totalBytes': totalBytes,
    if (reason != null) 'reason': reason,
    'canCancel': canCancel,
    'checking': checking,
    'upToDate': upToDate,
    if (availableVersion != null) 'availableVersion': availableVersion,
    if (availableVersionCode != null)
      'availableVersionCode': availableVersionCode,
    'releaseNotes': releaseNotes,
    'distributionFlavor': distributionFlavor,
    'isStoreManaged': isStoreManaged,
    'storeDisplayName': storeDisplayName,
  };
}
