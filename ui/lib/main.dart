import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'bridge/frb_generated.dart';
import 'bridge/api.dart' as native;

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  String? failure;
  try {
    final dir = File(Platform.resolvedExecutable).parent.path;
    final path = Platform.isMacOS
        ? '$dir/../Frameworks/libciphershare.dylib'
        : Platform.isWindows
        ? '$dir/ciphershare.dll'
        : Platform.isAndroid
        ? 'libciphershare.so'
        : '$dir/lib/libciphershare.so';
    await RustLib.init(externalLibrary: ExternalLibrary.open(path));
  } catch (_) {
    failure =
        'Native library unavailable. Install the matching CipherShare engine.';
  }
  runApp(CipherShare(failure: failure));
}

class CipherShare extends StatefulWidget {
  const CipherShare({super.key, this.failure});
  final String? failure;
  @override
  State<CipherShare> createState() => _CipherShareState();
}

class _CipherShareState extends State<CipherShare> {
  bool dark = true;
  ThemeData theme(Brightness brightness) {
    final night = brightness == Brightness.dark;
    final scheme =
        ColorScheme.fromSeed(
          seedColor: const Color(0xff7660ff),
          brightness: brightness,
        ).copyWith(
          primary: night ? const Color(0xffb8aaff) : const Color(0xff5842ca),
          surface: night ? const Color(0xff191a24) : Colors.white,
        );
    return ThemeData(
      colorScheme: scheme,
      scaffoldBackgroundColor: night
          ? const Color(0xff101119)
          : const Color(0xfff4f5fb),
      inputDecorationTheme: const InputDecorationTheme(
        border: OutlineInputBorder(),
        isDense: true,
      ),
      filledButtonTheme: const FilledButtonThemeData(
        style: ButtonStyle(minimumSize: WidgetStatePropertyAll(Size(96, 48))),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => MaterialApp(
    debugShowCheckedModeBanner: false,
    title: 'CipherShare',
    theme: theme(Brightness.light),
    darkTheme: theme(Brightness.dark),
    themeMode: dark ? ThemeMode.dark : ThemeMode.light,
    home: Dashboard(
      error: widget.failure,
      dark: dark,
      toggle: () => setState(() => dark = !dark),
    ),
  );
}

class Dashboard extends StatefulWidget {
  const Dashboard({
    super.key,
    required this.error,
    required this.dark,
    required this.toggle,
  });
  final String? error;
  final bool dark;
  final VoidCallback toggle;
  @override
  State<Dashboard> createState() => _DashboardState();
}

class _DashboardState extends State<Dashboard> {
  static const pages = ['Transfer', 'Devices', 'History', 'Settings'];
  static const icons = [
    Icons.swap_vert_rounded,
    Icons.devices_rounded,
    Icons.history_rounded,
    Icons.tune_rounded,
  ];
  final address = TextEditingController(),
      relay = TextEditingController(),
      code = TextEditingController(),
      pin = TextEditingController();
  final files = <String>{};
  final nearby = <String>[];
  Map profile = {}, stats = {};
  String? peer, folder, issue;
  int route = 0;
  bool receive = false,
      visible = true,
      busy = false,
      paused = false,
      scanning = false,
      hover = false,
      scanned = false;
  int page = 0;
  ColorScheme get colors => Theme.of(context).colorScheme;
  bool get available => profile.isNotEmpty && !busy;
  String short(String s) =>
      '${s.substring(0, 10)}…${s.substring(s.length - 8)}';
  String size(num n) => n < 1024
      ? '$n B'
      : n < 1048576
      ? '${(n / 1024).toStringAsFixed(1)} KiB'
      : '${(n / 1048576).toStringAsFixed(1)} MiB';

  @override
  void initState() {
    super.initState();
    issue = widget.error;
    if (issue == null) {
      refresh();
      scan();
    }
  }

  @override
  void dispose() {
    for (final c in [code, pin, address, relay]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<dynamic> call(
    String op, [
    Map<String, dynamic> args = const {},
  ]) async {
    final value = jsonDecode(
      await native.request(input: jsonEncode({'op': op, ...args})),
    );
    if (value is Map && value['error'] != null && op != 'status') {
      throw Exception(value['error']);
    }
    return value;
  }

  void note(Object message) {
    if (mounted) {
      ScaffoldMessenger.of(context)
        ..hideCurrentSnackBar()
        ..showSnackBar(SnackBar(content: Text(message.toString())));
    }
  }

  Future<void> refresh([
    String op = 'snapshot',
    Map<String, dynamic> args = const {},
  ]) async {
    try {
      final data = await call(op, args);
      if (!mounted) return;
      setState(() {
        profile = data;
        issue = null;
        final peers = profile['peers'] as List;
        if (!peers.contains(peer)) peer = peers.firstOrNull;
        if (op == 'pair') {
          peer = args['id'];
          code.clear();
          pin.clear();
        }
      });
      if (op == 'pair') note('Fingerprint verified. Device trusted.');
    } catch (e) {
      if (op == 'snapshot' && mounted) {
        setState(
          () => issue =
              'Device identity unavailable. Unlock your system key storage and retry.',
        );
      } else {
        note(e);
      }
    }
  }

  Future<void> scan() async {
    if (scanning) return;
    setState(() => scanning = true);
    try {
      final result = await call('discover');
      if (mounted) {
        setState(() {
          nearby
            ..clear()
            ..addAll(List<String>.from(result));
          scanned = true;
        });
      }
    } catch (_) {
      note('Local discovery unavailable. Enter an address manually.');
    } finally {
      if (mounted) setState(() => scanning = false);
    }
  }

  Future<void> pick(bool directory) async {
    try {
      if (directory) {
        final dir = await FilePicker.platform.getDirectoryPath();
        if (dir != null && mounted) {
          setState(() {
            if (receive) {
              folder = dir;
            } else {
              files.add(dir);
            }
          });
        }
      } else {
        final selected = await FilePicker.platform.pickFiles(
          allowMultiple: true,
        );
        if (selected != null && mounted) {
          setState(() => files.addAll(selected.paths.whereType<String>()));
        }
      }
    } catch (_) {
      note('File picker unavailable. Check file access permissions.');
    }
  }

  Future<void> start() async {
    setState(() {
      busy = true;
      paused = false;
      stats = {};
    });
    try {
      await call('start', {
        'job': {
          'address': receive
              ? (route == 0 ? '0.0.0.0:45454' : '0.0.0.0:0')
              : (route == 0 ? address.text.trim() : relay.text.trim()),
          if (route != 0) 'route': [relay.text.trim(), route == 1],
          'peer': peer,
          'paths': receive ? [] : files.toList(),
          'output': receive ? folder : null,
          'visible': receive && visible && route == 0,
        },
      });
      while (mounted) {
        await Future<void>.delayed(const Duration(milliseconds: 300));
        final data = await call('status');
        if (!mounted) return;
        if (data['active'] != true) {
          note(data['error'] ?? 'Verified • ${size(data['bytes'])}');
          break;
        }
        setState(() => stats = data);
      }
    } catch (e) {
      note(e);
    } finally {
      if (mounted) {
        setState(() => busy = false);
        await refresh();
      }
    }
  }

  Future<void> control(String op) async {
    try {
      await call(op);
      if (mounted) setState(() => paused = op == 'pause');
    } catch (e) {
      note(e);
    }
  }

  Widget panel(List<Widget> children) => Container(
    width: double.infinity,
    margin: const EdgeInsets.only(bottom: 16),
    padding: const EdgeInsets.all(20),
    decoration: BoxDecoration(
      color: colors.surface,
      borderRadius: BorderRadius.circular(22),
      border: Border.all(color: colors.outlineVariant.withValues(alpha: .4)),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 14,
      children: children,
    ),
  );
  Widget title(String s) => Text(
    s,
    style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600),
  );
  Widget hint(String s) =>
      Text(s, style: TextStyle(color: colors.onSurfaceVariant, height: 1.5));
  Widget copy(String label, String text) => OutlinedButton.icon(
    onPressed: () async {
      await Clipboard.setData(ClipboardData(text: text));
      note('Copied');
    },
    icon: const Icon(Icons.copy, size: 16),
    label: Text(label),
  );
  Widget transfer() {
    final total = stats['size'] ?? 0;
    final pos = stats['pos'] ?? 0;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (busy)
          panel([
            title(
              paused
                  ? 'Paused'
                  : stats.isEmpty
                  ? (receive
                        ? 'Waiting for sender'
                        : 'Connecting or preparing files')
                  : '${receive ? "Receiving" : "Sending"} • current file',
            ),
            LinearProgressIndicator(value: total > 0 ? pos / total : null),
            if (stats.isNotEmpty)
              hint(
                '${size(pos)} of ${size(total)}   •   ${size(stats['speed'].round())}/s',
              ),
            Wrap(
              spacing: 12,
              children: [
                FilledButton.tonal(
                  onPressed: () => control(paused ? 'resume' : 'pause'),
                  child: Text(paused ? 'Resume' : 'Pause'),
                ),
                TextButton(
                  onPressed: () => control('cancel'),
                  child: const Text('Cancel'),
                ),
              ],
            ),
          ]),
        panel([
          SegmentedButton<bool>(
            showSelectedIcon: false,
            segments: const [
              ButtonSegment(
                value: false,
                label: Text('Send'),
                icon: Icon(Icons.north_east),
              ),
              ButtonSegment(
                value: true,
                label: Text('Receive'),
                icon: Icon(Icons.south_west),
              ),
            ],
            selected: {receive},
            onSelectionChanged: busy
                ? null
                : (s) => setState(() => receive = s.first),
          ),
          if (!receive) ...[
            DropTarget(
              enable: !busy,
              onDragEntered: (_) => setState(() => hover = true),
              onDragExited: (_) => setState(() => hover = false),
              onDragDone: (d) => setState(() {
                hover = false;
                files.addAll(d.files.map((f) => f.path));
              }),
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 180),
                padding: const EdgeInsets.symmetric(
                  vertical: 26,
                  horizontal: 12,
                ),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(16),
                  gradient: LinearGradient(
                    colors: [
                      colors.primary.withValues(alpha: hover ? 0.28 : 0.13),
                      colors.tertiary.withValues(alpha: .04),
                    ],
                  ),
                  border: Border.all(
                    color: colors.primary.withValues(alpha: hover ? 1 : .4),
                  ),
                ),
                child: Column(
                  spacing: 14,
                  children: [
                    CircleAvatar(
                      radius: 29,
                      backgroundColor: colors.primary.withValues(alpha: .16),
                      child: Icon(
                        Icons.drive_folder_upload_outlined,
                        size: 32,
                        color: colors.primary,
                      ),
                    ),
                    title(
                      Platform.isAndroid
                          ? 'Select files'
                          : 'Drop files or folders here',
                    ),
                    Wrap(
                      spacing: 10,
                      runSpacing: 10,
                      alignment: WrapAlignment.center,
                      children: [
                        FilledButton.tonalIcon(
                          onPressed: busy ? null : () => pick(false),
                          icon: const Icon(Icons.add),
                          label: const Text('Files'),
                        ),
                        OutlinedButton.icon(
                          onPressed: busy ? null : () => pick(true),
                          icon: const Icon(Icons.create_new_folder_outlined),
                          label: const Text('Folder'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
            for (final f in files)
              ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(f, maxLines: 1, overflow: TextOverflow.ellipsis),
                trailing: IconButton(
                  tooltip: 'Remove',
                  onPressed: busy
                      ? null
                      : () => setState(() => files.remove(f)),
                  icon: const Icon(Icons.close),
                ),
              ),
          ] else ...[
            hint(
              route == 0
                  ? 'Accept one transfer on UDP port 45454. Use a private destination folder.'
                  : 'Use the same rendezvous server on both devices. Choose a private destination.',
            ),
            OutlinedButton.icon(
              onPressed: busy ? null : () => pick(true),
              icon: const Icon(Icons.folder_open),
              label: Text(folder ?? 'Choose destination'),
            ),
          ],
          if (peer == null)
            OutlinedButton.icon(
              onPressed: () => setState(() => page = 1),
              icon: const Icon(Icons.add_link),
              label: const Text('Pair a device'),
            )
          else
            DropdownButtonFormField<String>(
              value: peer,
              isExpanded: true,
              decoration: const InputDecoration(
                labelText: 'Trusted fingerprint',
              ),
              items: [
                for (String id in profile['peers'])
                  DropdownMenuItem(value: id, child: Text(short(id))),
              ],
              onChanged: busy ? null : (s) => setState(() => peer = s),
            ),
          DropdownButtonFormField<int>(
            value: route,
            isExpanded: true,
            decoration: const InputDecoration(labelText: 'Connection'),
            items: const [
              DropdownMenuItem(value: 0, child: Text('Local network')),
              DropdownMenuItem(
                value: 1,
                child: Text('Direct with relay fallback'),
              ),
              DropdownMenuItem(value: 2, child: Text('Relay only')),
            ],
            onChanged: busy ? null : (v) => setState(() => route = v!),
          ),
          if (route != 0) ...[
            hint(
              'Use a trusted server. It can see both IP addresses. File contents stay encrypted.',
            ),
            TextField(
              controller: relay,
              enabled: !busy,
              onChanged: (_) => setState(() {}),
              decoration: const InputDecoration(
                labelText: 'Relay IPv4 address and port',
                hintText: '192.0.2.5:47000',
              ),
            ),
          ],
          if (!receive && route == 0)
            TextField(
              enabled: !busy,
              controller: address,
              onChanged: (_) => setState(() {}),
              decoration: const InputDecoration(
                labelText: 'Receiver IP and port',
                hintText: '192.168.1.8:45454',
              ),
            ),
          FilledButton.icon(
            onPressed:
                available &&
                    peer != null &&
                    (route == 0
                        ? receive || address.text.trim().isNotEmpty
                        : relay.text.trim().isNotEmpty) &&
                    (receive ? folder != null : files.isNotEmpty)
                ? start
                : null,
            icon: const Icon(Icons.lock_outline, size: 18),
            label: Text(receive ? 'Start listening' : 'Send securely'),
          ),
        ]),
        panel([
          Row(
            children: [
              Expanded(child: title('Nearby devices')),
              IconButton(
                tooltip: 'Scan again',
                onPressed: scanning || widget.error != null ? null : scan,
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
          if (scanning)
            const LinearProgressIndicator()
          else if (nearby.isEmpty)
            hint(
              scanned
                  ? 'No receivers found. Start Receive on the other device.'
                  : 'Discovery unavailable.',
            )
          else
            for (final a in nearby)
              ListTile(
                leading: const Icon(Icons.wifi),
                title: Text(a),
                subtitle: const Text('Address only • verify separately'),
                onTap: busy
                    ? null
                    : () => setState(() {
                        route = 0;
                        address.text = a;
                        receive = false;
                      }),
              ),
        ]),
      ],
    );
  }

  Widget devices() => Column(
    children: [
      if (profile.isNotEmpty)
        panel([
          title('This device'),
          Center(
            child: QrImageView(
              data: profile['id'],
              size: 170,
              backgroundColor: Colors.white,
            ),
          ),
          hint(
            'Scan this fingerprint with the other device’s QR reader. Compare all 64 characters over a trusted channel.',
          ),
          SelectableText(
            profile['id'],
            style: const TextStyle(fontFamily: 'monospace'),
          ),
          Wrap(
            spacing: 10,
            children: [
              copy('Fingerprint', profile['id']),
              copy('Pairing code', profile['code']),
            ],
          ),
        ]),
      panel([
        title('Pair a device'),
        hint(
          'Paste the public code and independently verified fingerprint. Repeat on the other device.',
        ),
        TextField(
          controller: code,
          decoration: const InputDecoration(labelText: 'Public pairing code'),
        ),
        TextField(
          controller: pin,
          decoration: const InputDecoration(
            labelText: 'Verified SHA-256 fingerprint',
          ),
        ),
        FilledButton(
          onPressed: available
              ? () => refresh('pair', {
                  'id': pin.text.trim().toLowerCase(),
                  'code': code.text.trim(),
                })
              : null,
          child: const Text('Verify and trust'),
        ),
      ]),
      panel([
        title('Trusted devices'),
        if (peer == null) hint('No paired devices yet.'),
        for (String id in profile['peers'] ?? [])
          ListTile(
            contentPadding: EdgeInsets.zero,
            title: SelectableText(
              id,
              style: const TextStyle(fontFamily: 'monospace', fontSize: 13),
            ),
            trailing: IconButton(
              tooltip: 'Forget device',
              onPressed: available
                  ? () => confirm(
                      'Forget this device?',
                      () => refresh('forget', {'id': id}),
                    )
                  : null,
              icon: const Icon(Icons.link_off),
            ),
          ),
      ]),
    ],
  );
  Future<void> confirm(String label, VoidCallback action) async {
    if (await showDialog<bool>(
          context: context,
          builder: (ctx) => AlertDialog(
            title: Text(label),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(ctx, false),
                child: const Text('Cancel'),
              ),
              FilledButton(
                onPressed: () => Navigator.pop(ctx, true),
                child: const Text('Confirm'),
              ),
            ],
          ),
        ) ==
        true) {
      action();
    }
  }

  Widget history() => panel([
    title('Completed transfers'),
    if ((profile['history'] ?? []).isEmpty)
      hint(
        'Completed transfers will appear here. File names stay out of history.',
      )
    else ...[
      for (final item in profile['history'])
        ListTile(
          contentPadding: EdgeInsets.zero,
          leading: Icon(
            item['direction'] == 'send' ? Icons.north_east : Icons.south_west,
          ),
          title: Text(
            '${item["direction"] == "send" ? "Sent" : "Received"}  •  ${size(item["bytes"])}',
          ),
          subtitle: Text('${short(item["peer"])}\n${item["time"]} UTC'),
        ),
      TextButton(
        onPressed: available
            ? () => confirm('Clear local history?', () => refresh('clear'))
            : null,
        child: const Text('Clear history'),
      ),
    ],
  ]);
  Widget settings() => panel([
    title('Preferences'),
    SwitchListTile(
      contentPadding: EdgeInsets.zero,
      value: widget.dark,
      onChanged: (_) => widget.toggle(),
      title: const Text('Dark mode'),
    ),
    SwitchListTile(
      contentPadding: EdgeInsets.zero,
      value: visible,
      onChanged: busy ? null : (v) => setState(() => visible = v),
      title: const Text('Advertise while receiving'),
      subtitle: const Text(
        'Share the listening address on this network using mDNS.',
      ),
    ),
    title('Security'),
    hint(
      'Only the selected trusted device can connect. Keys use system credential storage. Incomplete files remain in the destination for resume.',
    ),
    hint(
      'Preferences apply to this session. Use the CLI for offline packages. Use an external QR reader for fingerprint scanning.',
    ),
  ]);

  @override
  Widget build(BuildContext context) {
    final wide = MediaQuery.sizeOf(context).width >= 760;
    final content = SingleChildScrollView(
      key: ValueKey(page),
      padding: EdgeInsets.all(wide ? 32 : 16),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 710),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                pages[page],
                style: const TextStyle(
                  fontSize: 32,
                  letterSpacing: -1,
                  fontWeight: FontWeight.bold,
                ),
              ),
              const SizedBox(height: 18),
              if (issue != null)
                panel([
                  Text(issue!, style: TextStyle(color: colors.error)),
                  if (widget.error == null)
                    OutlinedButton(
                      onPressed: () => refresh(),
                      child: const Text('Retry'),
                    ),
                ]),
              switch (page) {
                0 => transfer(),
                1 => devices(),
                2 => history(),
                _ => settings(),
              },
            ],
          ),
        ),
      ),
    );
    return Scaffold(
      appBar: AppBar(
        backgroundColor: colors.surface,
        title: Row(
          children: [
            Icon(Icons.join_inner_rounded, color: colors.primary, size: 30),
            const SizedBox(width: 10),
            const Text(
              'CipherShare',
              style: TextStyle(
                fontSize: 21,
                fontWeight: FontWeight.w700,
                letterSpacing: -.7,
              ),
            ),
          ],
        ),
        actions: [
          if (busy)
            TextButton(
              onPressed: () => setState(() => page = 0),
              child: Text(paused ? 'Paused' : 'Active transfer'),
            ),
          IconButton(
            tooltip: 'Change theme',
            onPressed: widget.toggle,
            icon: Icon(
              widget.dark
                  ? Icons.light_mode_outlined
                  : Icons.dark_mode_outlined,
            ),
          ),
          const SizedBox(width: 10),
        ],
      ),
      body: SafeArea(
        child: wide
            ? Row(
                children: [
                  NavigationRail(
                    extended: true,
                    minExtendedWidth: 192,
                    destinations: [
                      for (var i = 0; i < 4; i++)
                        NavigationRailDestination(
                          icon: Icon(icons[i]),
                          label: Text(pages[i]),
                        ),
                    ],
                    selectedIndex: page,
                    onDestinationSelected: (i) => setState(() => page = i),
                  ),
                  Expanded(child: content),
                ],
              )
            : content,
      ),
      bottomNavigationBar: wide
          ? null
          : NavigationBar(
              selectedIndex: page,
              onDestinationSelected: (i) => setState(() => page = i),
              destinations: [
                for (var i = 0; i < 4; i++)
                  NavigationDestination(icon: Icon(icons[i]), label: pages[i]),
              ],
            ),
    );
  }
}
