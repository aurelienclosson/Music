import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import '../models/track.dart';

/// Deterministic track fixtures shared by Desktop QA launch and Golden tests.
List<TrackItem> qaSeedTracks() {
  return const <TrackItem>[
    TrackItem(
      id: 'trk_origami',
      title: 'Origami Master',
      artist: 'Brandon Fiechter',
      artistId: 'UCartist_brandon',
      album: 'Sakura Skies',
      albumId: 'MPREb_sakura',
      cover: 'seao://qa_cover_moon',
      durationSeconds: 234,
      isLiked: true,
      isOffline: true,
    ),
    TrackItem(
      id: 'trk_snap',
      title: 'SNAP',
      artist: 'Rosa Linn',
      artistId: 'UCartist_rosa',
      album: 'SNAP',
      albumId: 'MPREb_snap',
      cover: 'seao://qa_cover_sunset',
      durationSeconds: 179,
      isLiked: true,
      isOffline: true,
    ),
    TrackItem(
      id: 'trk_hold_my_hand',
      title: 'Hold My Hand',
      artist: 'Lady Gaga',
      artistId: 'UCartist_gaga',
      album: 'Top Gun: Maverick',
      albumId: 'MPREb_horizon',
      cover: 'seao://qa_cover_mist',
      durationSeconds: 225,
    ),
    TrackItem(
      id: 'trk_midnight_echo',
      title: 'Midnight Echo',
      artist: 'Koda',
      artistId: 'UCartist_koda',
      album: 'Nocturnes',
      albumId: 'MPREb_wave',
      cover: 'seao://qa_cover_wave',
      durationSeconds: 252,
      isLiked: true,
      isOffline: true,
    ),
    TrackItem(
      id: 'trk_cherry_mist',
      title: 'Cherry Mist',
      artist: 'Nori',
      artistId: 'UCartist_nori',
      album: 'Spring Haze',
      albumId: 'MPREb_rain',
      cover: 'seao://qa_cover_rain',
      durationSeconds: 208,
      isOffline: true,
    ),
    TrackItem(
      id: 'trk_golden_hour',
      title: 'Golden Hour',
      artist: 'JVKE',
      artistId: 'UCartist_jvke',
      album: 'this is what ____ feels like',
      albumId: 'MPREb_dunes',
      cover: 'seao://qa_cover_dunes',
      durationSeconds: 209,
      isLiked: true,
      isOffline: true,
    ),
  ];
}

/// Generates a rich procedural cover atlas as base64-encoded PNGs purely in RAM.
Map<String, String> buildDesktopCoverAtlas() {
  return <String, String>{
    'qa_cover_moon': _encodeProceduralPng(
      top: const <int>[92, 108, 146],
      bottom: const <int>[58, 49, 64],
      orbColor: const <int>[235, 186, 200],
      orbCenterX: 0.50,
      orbCenterY: 0.44,
      orbRadius: 0.31,
      wave: false,
    ),
    'qa_cover_wave': _encodeProceduralPng(
      top: const <int>[30, 32, 74],
      bottom: const <int>[26, 20, 42],
      orbColor: const <int>[116, 205, 248],
      orbCenterX: 0.56,
      orbCenterY: 0.48,
      orbRadius: 0.36,
      wave: true,
    ),
    'qa_cover_sunset': _encodeProceduralPng(
      top: const <int>[198, 92, 54],
      bottom: const <int>[48, 28, 26],
      orbColor: const <int>[248, 178, 98],
      orbCenterX: 0.54,
      orbCenterY: 0.52,
      orbRadius: 0.32,
      wave: false,
    ),
    'qa_cover_rain': _encodeProceduralPng(
      top: const <int>[42, 52, 66],
      bottom: const <int>[30, 26, 30],
      orbColor: const <int>[214, 96, 118],
      orbCenterX: 0.48,
      orbCenterY: 0.46,
      orbRadius: 0.28,
      wave: true,
    ),
    'qa_cover_mist': _encodeProceduralPng(
      top: const <int>[202, 214, 218],
      bottom: const <int>[92, 136, 144],
      orbColor: const <int>[232, 240, 242],
      orbCenterX: 0.50,
      orbCenterY: 0.28,
      orbRadius: 0.42,
      wave: false,
    ),
    'qa_cover_dunes': _encodeProceduralPng(
      top: const <int>[124, 96, 128],
      bottom: const <int>[84, 58, 48],
      orbColor: const <int>[232, 176, 124],
      orbCenterX: 0.58,
      orbCenterY: 0.62,
      orbRadius: 0.38,
      wave: true,
    ),
  };
}

/// Encodes a solid-color RGB PNG in RAM and returns its base64 representation.
String encodeSolidCoverPngBase64(int r, int g, int b, {int size = 64}) {
  final raw = BytesBuilder(copy: false);
  for (var y = 0; y < size; y++) {
    raw.addByte(0);
    for (var x = 0; x < size; x++) {
      raw.addByte(r);
      raw.addByte(g);
      raw.addByte(b);
    }
  }
  return base64Encode(_wrapPng(size, size, raw.toBytes()));
}

String _encodeProceduralPng({
  required List<int> top,
  required List<int> bottom,
  required List<int> orbColor,
  required double orbCenterX,
  required double orbCenterY,
  required double orbRadius,
  required bool wave,
  int size = 96,
}) {
  final raw = BytesBuilder(copy: false);
  for (var y = 0; y < size; y++) {
    raw.addByte(0);
    final ny = y / (size - 1);
    for (var x = 0; x < size; x++) {
      final nx = x / (size - 1);
      var r = top[0] + (bottom[0] - top[0]) * ny;
      var g = top[1] + (bottom[1] - top[1]) * ny;
      var b = top[2] + (bottom[2] - top[2]) * ny;

      final dx = nx - orbCenterX;
      final dy = ny - orbCenterY;
      final dist = math.sqrt(dx * dx + dy * dy);
      final glow = math.max(0.0, 1.0 - dist / (orbRadius * 1.45));
      final glowCurve = glow * glow;
      r += (orbColor[0] - r) * glowCurve * 0.85;
      g += (orbColor[1] - g) * glowCurve * 0.85;
      b += (orbColor[2] - b) * glowCurve * 0.85;

      if (wave) {
        final band =
            0.5 +
            0.16 * math.sin(nx * math.pi * 3.0) +
            0.06 * math.cos(nx * math.pi * 5.0);
        final dBand = (ny - band).abs();
        final ribbon = math.max(0.0, 1.0 - dBand / 0.14);
        final boost = ribbon * ribbon * 0.65;
        r += (orbColor[0] - r) * boost;
        g += (orbColor[1] - g) * boost;
        b += (orbColor[2] - b) * boost;
      }

      raw.addByte(r.round().clamp(16, 250));
      raw.addByte(g.round().clamp(14, 248));
      raw.addByte(b.round().clamp(14, 248));
    }
  }
  return base64Encode(_wrapPng(size, size, raw.toBytes()));
}

Uint8List _wrapPng(int width, int height, Uint8List scanlines) {
  final out = BytesBuilder(copy: false);
  out.add(const <int>[137, 80, 78, 71, 13, 10, 26, 10]);

  final ihdr = ByteData(13)
    ..setUint32(0, width)
    ..setUint32(4, height)
    ..setUint8(8, 8)
    ..setUint8(9, 2)
    ..setUint8(10, 0)
    ..setUint8(11, 0)
    ..setUint8(12, 0);
  _writeChunk(out, 'IHDR', ihdr.buffer.asUint8List());
  _writeChunk(out, 'IDAT', Uint8List.fromList(zlib.encode(scanlines)));
  _writeChunk(out, 'IEND', Uint8List(0));
  return out.toBytes();
}

void _writeChunk(BytesBuilder out, String type, Uint8List data) {
  final len = ByteData(4)..setUint32(0, data.length);
  out.add(len.buffer.asUint8List());
  final typeBytes = ascii.encode(type);
  out.add(typeBytes);
  out.add(data);
  var crc = 0xFFFFFFFF;
  for (final byte in typeBytes) {
    crc = _crcUpdate(crc, byte);
  }
  for (final byte in data) {
    crc = _crcUpdate(crc, byte);
  }
  final crcBuf = ByteData(4)..setUint32(0, crc ^ 0xFFFFFFFF);
  out.add(crcBuf.buffer.asUint8List());
}

int _crcUpdate(int crc, int byte) {
  var c = (crc ^ byte) & 0xFFFFFFFF;
  for (var i = 0; i < 8; i++) {
    c = (c & 1) != 0 ? (0xEDB88320 ^ (c >>> 1)) : (c >>> 1);
  }
  return c;
}
