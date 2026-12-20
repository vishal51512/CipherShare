import 'dart:convert';
import 'dart:io';
import 'package:ciphershare/bridge/api.dart';
import 'package:ciphershare/bridge/frb_generated.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:flutter_test/flutter_test.dart';

void main() {
  test(
    'Rust bridge and system credential storage agree with the CLI',
    () async {
      final lib = File('../target/debug/libciphershare.so').absolute;
      await RustLib.init(externalLibrary: ExternalLibrary.open(lib.path));
      final cli = await Process.run('../target/debug/ciphershare', [
        'identity',
      ]);
      expect(cli.exitCode, 0);
      final result = jsonDecode(await request(input: '{"op":"snapshot"}'));
      expect(result['id'], (cli.stdout as String).split('\n').first);
      expect(result['history'], isList);
      expect(result['peers'], isList);
      RustLib.dispose();
    },
    skip: Platform.environment['CIPHERSHARE_KEYRING_TEST'] != '1',
  );
}
