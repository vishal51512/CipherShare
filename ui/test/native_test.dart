import 'dart:convert';
import 'dart:io';
import 'package:ciphershare/bridge/api.dart';
import 'package:ciphershare/bridge/frb_generated.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:flutter_test/flutter_test.dart';

Future<dynamic> invoke(
  String op, [
  Map<String, dynamic> args = const {},
]) async {
  final result = jsonDecode(
    await request(input: jsonEncode({'op': op, ...args})),
  );
  if (result is Map && result.containsKey('error')) fail(result['error']);
  return result;
}

void main() {
  test(
    'Bridge pairs with a CLI receiver and sends a verified file',
    () async {
      final lib = File('../target/debug/libciphershare.so').absolute;
      await RustLib.init(externalLibrary: ExternalLibrary.open(lib.path));
      const cli = '../target/debug/ciphershare';
      final tmp = await Directory.systemTemp.createTemp('ciphershare-');
      final profile = ['--portable', '${tmp.path}/receiver'];
      final local = await invoke('snapshot');
      final identity = await Process.run(cli, ['identity']);
      expect(identity.exitCode, 0);
      expect(local['id'], (identity.stdout as String).split('\n').first);
      final remote = await Process.run(cli, [...profile, 'identity']);
      expect(remote.exitCode, 0);
      final parts = (remote.stdout as String).split('\n');
      await invoke('pair', {'id': parts[0], 'code': parts[1]});
      final result = await Process.run(cli, [
        ...profile,
        'pair',
        local['code'],
        local['id'],
      ]);
      expect(result.exitCode, 0);
      final source = File('${tmp.path}/sample');
      final bytes = List<int>.generate(300000, (i) => i % 251);
      await source.writeAsBytes(bytes);
      final receiver = await Process.start(cli, [
        ...profile,
        'receive',
        local['id'],
        '${tmp.path}/out',
        '--hidden',
        '--bind',
        '127.0.0.1:0',
      ]);
      try {
        final address = await receiver.stderr
            .transform(utf8.decoder)
            .transform(const LineSplitter())
            .asBroadcastStream()
            .firstWhere((line) => line.startsWith('Listening'))
            .timeout(const Duration(seconds: 10));
        await invoke('start', {
          'job': {
            'peer': parts[0],
            'address': address.split(' ').last,
            'paths': [source.path],
            'output': null,
            'visible': false,
          },
        });
        final deadline = DateTime.now().add(const Duration(seconds: 20));
        while (true) {
          final progress = await invoke('status');
          if (progress['active'] == false) {
            expect(progress['bytes'], bytes.length);
            break;
          }
          expect(DateTime.now().isBefore(deadline), isTrue);
          await Future<void>.delayed(const Duration(milliseconds: 100));
        }
        expect(await receiver.exitCode.timeout(const Duration(seconds: 5)), 0);
        expect(await File('${tmp.path}/out/sample').readAsBytes(), bytes);
        final snapshot = await invoke('snapshot');
        expect(snapshot['history'].first['peer'], parts[0]);
      } finally {
        receiver.kill();
        await invoke('forget', {'id': parts[0]});
        await tmp.delete(recursive: true);
        RustLib.dispose();
      }
    },
    skip: Platform.environment['CIPHERSHARE_KEYRING_TEST'] != '1',
    timeout: const Timeout(Duration(minutes: 2)),
  );
}
