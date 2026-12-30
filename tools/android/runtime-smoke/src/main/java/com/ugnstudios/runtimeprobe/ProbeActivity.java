package com.ugnstudios.runtimeprobe;

import android.app.Activity;
import android.os.Bundle;
import android.util.Log;
import android.widget.TextView;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

/** Disposable offline subprocess probe. Not the UGN player app or an entitlement grant. */
public final class ProbeActivity extends Activity {
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private volatile Process current;
    private volatile boolean closed;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        TextView view = new TextView(this);
        view.setText(R.string.running); view.setTextSize(20); view.setPadding(24, 48, 24, 24);
        setContentView(view);
        worker.execute(() -> {
            boolean okay = false;
            JSONObject result = new JSONObject();
            try {
                JSONObject manifest = new JSONObject(asset("runtime-probe/manifest.json", 256 * 1024));
                require(manifest.getInt("schema_version") == 1 && manifest.getBoolean("compatibility_only"));
                require(!manifest.getBoolean("trusted_for_distribution"));
                File home = File.createTempFile("jdk-home-", "", getFilesDir());
                require(home.delete() && home.mkdir());
                File nativeDir = new File(getApplicationInfo().nativeLibraryDir).getCanonicalFile();
                JSONArray data = manifest.getJSONArray("data_files");
                for (int i = 0; i < data.length(); i++) {
                    JSONObject item = data.getJSONObject(i);
                    File target = inside(home, item.getString("path"));
                    require(target.getParentFile().isDirectory() || target.getParentFile().mkdirs());
                    copyAsset(item.getString("asset"), target, item.getString("sha256"), item.getLong("bytes"));
                }
                JSONArray code = manifest.getJSONArray("native_files");
                for (int i = 0; i < code.length(); i++) {
                    JSONObject item = code.getJSONObject(i);
                    String installed = item.getString("installed_name");
                    require(installed.matches("lib[A-Za-z0-9_+.=-]+\\.so"));
                    File binary = new File(nativeDir, installed).getCanonicalFile();
                    require(binary.getParentFile().equals(nativeDir) && binary.isFile() && !binary.canWrite());
                    require(binary.length() == item.getLong("bytes") && hash(binary).equals(item.getString("sha256")));
                    File link = inside(home, item.getString("path"));
                    require(link.getParentFile().isDirectory() || link.getParentFile().mkdirs());
                    Files.createSymbolicLink(link.toPath(), binary.toPath());
                }
                JSONArray fixtures = manifest.getJSONArray("fixture_files");
                require(fixtures.length() > 0 && fixtures.length() <= 16);
                for (int i = 0; i < fixtures.length(); i++) {
                    JSONObject compiled = fixtures.getJSONObject(i);
                    String name = compiled.getString("path");
                    require(name.startsWith("classes/dev/ugnstudios/probe/") && name.endsWith(".class"));
                    File fixture = inside(home, name);
                    require(fixture.getParentFile().isDirectory() || fixture.getParentFile().mkdirs());
                    copyAsset(compiled.getString("asset"), fixture, compiled.getString("sha256"), compiled.getLong("bytes"));
                }
                File launcher = new File(nativeDir, manifest.getString("launcher")).getCanonicalFile();
                require(launcher.getParentFile().equals(nativeDir) && launcher.canExecute() && !launcher.canWrite());
                File output = new File(home, "fixture-output.txt");
                String captured = run(launcher, home, nativeDir, Arrays.asList("-Xmx128M", "-XX:+UseSerialGC", "-Djava.awt.headless=true",
                    "-cp", new File(home, "classes").getAbsolutePath(), "dev.ugnstudios.probe.UgnRuntimeFixture", output.getAbsolutePath()));
                String expected = "UGN_JAVA25_FIXTURE_OK\nugn-runtime-fixture\n42\n";
                require(captured.contains("UGN_JAVA25_FIXTURE_OK") && output.length() <= 128 && new String(Files.readAllBytes(output.toPath()), StandardCharsets.UTF_8).equals(expected));
                result.put("java25_fixture_passed", true).put("readonly_apk_code", true)
                    .put("authentication_requested", false).put("game_assets_used", false)
                    .put("gameplay_verified", false).put("trusted_for_distribution", false);
                okay = true;
                Log.i("UGNJreSmoke", "java25-fixture-passed");
            } catch (Exception | LinkageError error) {
                try { result.put("java25_fixture_passed", false).put("error_type", error.getClass().getSimpleName()); }
                catch (Exception ignored) { }
                Log.i("UGNJreSmoke", "java25-fixture-failed");
            } finally {
                try { Files.write(new File(getFilesDir(), "probe-result.json").toPath(), result.toString().getBytes(StandardCharsets.UTF_8)); }
                catch (Exception ignored) { }
                boolean passed = okay;
                runOnUiThread(() -> { if (!closed) view.setText(passed ? R.string.success : R.string.failed); });
            }
        });
    }

    private String run(File launcher, File home, File nativeDir, List<String> arguments) throws Exception {
        require(!closed);
        List<String> command = new ArrayList<>(); command.add(launcher.getAbsolutePath());
        command.add("-Duser.home=" + home.getAbsolutePath());
        command.add("-Djava.io.tmpdir=" + home.getAbsolutePath());
        command.addAll(arguments);
        ProcessBuilder builder = new ProcessBuilder(command).directory(home).redirectErrorStream(true);
        Map<String, String> env = builder.environment();
        for (String name : Arrays.asList("JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS", "LD_PRELOAD")) env.remove(name);
        env.put("JAVA_HOME", home.getAbsolutePath()); env.put("LD_LIBRARY_PATH", nativeDir.getAbsolutePath());
        env.put("HOME", home.getAbsolutePath()); env.put("TMPDIR", home.getAbsolutePath());
        Process process = builder.start(); current = process;
        ExecutorService reader = Executors.newSingleThreadExecutor();
        try {
            require(!closed);
            Future<String> text = reader.submit(() -> {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream(); byte[] block = new byte[4096]; int count;
                while ((count = process.getInputStream().read(block)) >= 0) {
                    require(bytes.size() + count <= 32768); bytes.write(block, 0, count);
                }
                return new String(bytes.toByteArray(), StandardCharsets.UTF_8);
            });
            require(process.waitFor(60, TimeUnit.SECONDS) && process.exitValue() == 0 && !closed);
            return text.get(5, TimeUnit.SECONDS);
        } finally {
            if (process.isAlive()) process.destroyForcibly();
            try { process.waitFor(10, TimeUnit.SECONDS); }
            finally { current = null; reader.shutdownNow(); }
        }
    }

    private String asset(String name, int limit) throws Exception {
        try (InputStream input = getAssets().open(name)) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream(); byte[] block = new byte[4096]; int count;
            while ((count = input.read(block)) >= 0) { require(bytes.size() + count <= limit); bytes.write(block, 0, count); }
            return new String(bytes.toByteArray(), StandardCharsets.UTF_8);
        }
    }
    private void copyAsset(String name, File target, String expected, long length) throws Exception {
        require(name.startsWith("runtime-probe/") && !name.contains("..") && length >= 0 && length <= 256L * 1024 * 1024);
        try (InputStream input = getAssets().open(name); java.io.OutputStream output = Files.newOutputStream(target.toPath())) {
            byte[] block = new byte[64 * 1024]; long total = 0; int count;
            while ((count = input.read(block)) >= 0) { total += count; require(!closed && total <= length); output.write(block, 0, count); }
            require(total == length);
        }
        require(hash(target).equals(expected));
    }
    private static File inside(File root, String relative) throws Exception {
        require(!relative.startsWith("/") && !relative.contains("\\") && !relative.contains(":") && !Arrays.asList(relative.split("/")).contains(".."));
        File target = new File(root, relative).getCanonicalFile();
        require(target.getPath().startsWith(root.getCanonicalPath() + File.separator)); return target;
    }
    private static String hash(File path) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        try (InputStream input = Files.newInputStream(path.toPath())) { byte[] block = new byte[64 * 1024]; int count; while ((count = input.read(block)) >= 0) digest.update(block, 0, count); }
        StringBuilder result = new StringBuilder(); for (byte value : digest.digest()) result.append(String.format(java.util.Locale.ROOT, "%02x", value & 255)); return result.toString();
    }
    private static void require(boolean value) { if (!value) throw new IllegalStateException("Runtime probe contract failed"); }
    @Override public void onDestroy() {
        closed = true; Process process = current; if (process != null) process.destroyForcibly(); worker.shutdownNow(); super.onDestroy();
    }
}
