package com.ugnstudios.worlds;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InterruptedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.PosixFilePermission;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.UUID;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

/** Imports only this player's prepared resources. Never touches account stores or saves. */
final class ResourceArchive {
    static final long MAX_TOTAL = 2L * 1024 * 1024 * 1024;
    static final long MAX_FILE = 256L * 1024 * 1024;
    static final int MAX_FILES = 60000;
    static final String[] CORE = {
        "facts.json", "block-tags.json", "model-states.json", "cached-collision.nbt",
        "attributes.json", "block-behaviours.json", "command-registries.json", "commands.json",
        "creative-inventory.json", "damage-catalog.json", "damage-tags.json", "damage-types.json",
        "datafix-tables.json", "entity-models.json", "entity-types.json", "gameplay-facts.json",
        "items.json", "landing-definitions.json", "mob-data.json", "movement-properties.nbt",
        "occlusion.nbt", "player-float-ids.json", "registries.json", "render-definitions.json"
    };
    interface Progress { void update(int files, long bytes); }
    /** A cancellation/selected-account check, not an ownership grant. */
    interface PublicationCheck { void check() throws IOException; }
    interface CommitAction { void run() throws IOException; }
    /** Invoke the bounded action synchronously once, under the identity authority. */
    interface CommitGate { void commit(CommitAction action) throws IOException; }

    /** Created by this class under app-private storage; publication consumes it. */
    static final class PreparedStage implements AutoCloseable {
        private final File filesDir;
        private final File parent;
        private final File root;
        private boolean closed;

        private PreparedStage(File filesDir, File parent, String prefix) throws IOException {
            this.filesDir = filesDir;
            this.parent = parent;
            root = new File(parent, prefix + UUID.randomUUID());
            if (!root.mkdir()) throw new IOException("Resource staging unavailable");
        }

        File directory() throws IOException {
            if (closed || !resourceParent(filesDir, false).equals(parent)
                || !root.getCanonicalFile().equals(root) || Files.isSymbolicLink(root.toPath())
                || !root.isDirectory() || !root.getParentFile().equals(parent))
                throw new IOException("Resource staging is no longer an owned directory");
            return root;
        }

        @Override public void close() throws IOException {
            synchronized (ResourceArchive.class) {
                if (closed) return;
                if (Files.exists(root.toPath(), LinkOption.NOFOLLOW_LINKS)) {
                    directory();
                    removeOwned(root, parent);
                }
                closed = true;
            }
        }
    }

    static File resources(File filesDir) { return new File(filesDir, "resources/26.3"); }

    static boolean ready(File filesDir) {
        try { validate(new File(resourceParent(filesDir, false), "26.3")); return true; }
        catch (IOException | JSONException error) { return false; }
    }

    static synchronized void recover(File filesDir) throws IOException {
        File parent = resourceParent(filesDir, false);
        if (!parent.isDirectory()) return;
        File[] children = parent.listFiles();
        if (children == null) throw new IOException("Resource storage unreadable");
        List<File> backups = new ArrayList<>();
        for (File child : children) {
            if (child.getName().matches("\\.previous-[0-9a-f-]{36}") && !Files.isSymbolicLink(child.toPath())) backups.add(child);
        }
        File target = new File(parent, "26.3");
        if (!Files.exists(target.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            List<File> usable = new ArrayList<>();
            for (File backup : backups) {
                try { validate(backup); usable.add(backup); }
                catch (IOException | JSONException ignored) { }
            }
            // An interrupted replacement has one validated predecessor. Do not
            // guess between several backups or overwrite an existing folder.
            if (usable.size() == 1) move(usable.get(0), target);
        }
        boolean keepCurrent = false;
        if (!backups.isEmpty()) {
            try { validate(target); keepCurrent = true; }
            catch (IOException | JSONException ignored) { }
        }
        for (File child : children) {
            if (child.getName().matches("\\.import-[0-9a-f-]{36}")) removeOwned(child, parent);
            else if (keepCurrent && child.getName().matches("\\.previous-[0-9a-f-]{36}")) removeOwned(child, parent);
        }
    }

    static synchronized PreparedStage createPreparedStage(File filesDir) throws IOException {
        File parent = resourceParent(filesDir, true);
        // Recovery intentionally leaves these potentially active preparations alone.
        return new PreparedStage(parent.getParentFile(), parent, ".prepare-");
    }

    static synchronized void publishPrepared(PreparedStage stage, PublicationCheck check)
        throws IOException, JSONException {
        publishPrepared(stage, check, CommitAction::run);
    }

    static synchronized void publishPrepared(PreparedStage stage, PublicationCheck check, CommitGate gate)
        throws IOException, JSONException {
        if (stage == null || check == null || gate == null) throw new IOException("An owned stage and publication authority are required");
        try (PreparedStage owned = stage) {
            publish(owned, owned.directory(), check, gate);
        }
    }

    static synchronized void install(InputStream selected, File filesDir, Progress progress) throws IOException, JSONException {
        recover(filesDir);
        File parent = resourceParent(filesDir, true);
        try (PreparedStage stage = new PreparedStage(parent.getParentFile(), parent, ".import-")) {
            File staging = stage.directory();
            extract(selected, staging, progress);
            List<File> manifests = new ArrayList<>();
            findManifests(staging, manifests, 0);
            if (manifests.size() != 1) throw new IOException("Select one complete prepared resource folder");
            publish(stage, manifests.get(0).getParentFile(), () -> {}, CommitAction::run);
        }
    }

    private static void publish(PreparedStage stage, File prepared, PublicationCheck check, CommitGate gate)
        throws IOException, JSONException {
        File staging = stage.directory();
        if (!prepared.getCanonicalFile().equals(prepared.getAbsoluteFile())
            || !(prepared.equals(staging) || prepared.toPath().startsWith(staging.toPath())))
            throw new IOException("Prepared resources escaped their owned stage");
        validateTree(staging);
        validate(prepared);
        checkPublication(check);
        File parent = stage.parent;
        File target = new File(parent, "26.3");
        boolean replacing = Files.exists(target.toPath(), LinkOption.NOFOLLOW_LINKS);
        if (replacing) {
            if (!target.isDirectory() || Files.isSymbolicLink(target.toPath())) throw new IOException("Existing resources are not an owned directory");
            validateTree(target);
        }
        // All tree traversal/hashing is complete. Only bounded path checks,
        // renames and rollback may run while the identity authority is held.
        File[] backup = {null};
        boolean[] entered = {false}, published = {false};
        Thread publisherThread = Thread.currentThread();
        try {
            gate.commit(() -> {
                if (Thread.currentThread() != publisherThread || entered[0]) throw new IOException("Publication must run synchronously once");
                entered[0] = true;
                stage.directory();
                if (replacing != Files.exists(target.toPath(), LinkOption.NOFOLLOW_LINKS)
                    || replacing && (!target.isDirectory() || Files.isSymbolicLink(target.toPath())))
                    throw new IOException("Resource destination changed before publication");
                if (replacing) {
                    backup[0] = new File(parent, ".previous-" + UUID.randomUUID());
                    move(target, backup[0]);
                }
                try {
                    // Refusal after the backup move restores the exact predecessor.
                    checkPublication(check);
                    stage.directory();
                    move(prepared, target);
                    published[0] = true;
                } catch (IOException | RuntimeException error) {
                    if (backup[0] != null && !Files.exists(target.toPath(), LinkOption.NOFOLLOW_LINKS)) {
                        try { move(backup[0], target); }
                        catch (IOException rollback) { error.addSuppressed(rollback); }
                    }
                    throw error;
                }
            });
            if (!published[0]) throw new IOException("Publication authority did not commit the prepared resources");
        } finally {
            // Recursive deletion is deliberately outside the identity gate.
            if (published[0] && backup[0] != null) removeOwned(backup[0], parent);
        }
    }

    private static void checkPublication(PublicationCheck check) throws IOException {
        if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException("Resource publication canceled");
        check.check();
        if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException("Resource publication canceled");
    }

    private static File resourceParent(File filesDir, boolean create) throws IOException {
        // Context supplies the app-private home. Resolve platform ancestor aliases
        // once, then keep every managed child bound to that canonical directory.
        File home = filesDir.getCanonicalFile();
        if (!home.isDirectory() || Files.isSymbolicLink(filesDir.toPath()))
            throw new IOException("Resource storage must be an unlinked private directory");
        File parent = new File(home, "resources");
        if (!Files.exists(parent.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            if (create && !parent.mkdir()) throw new IOException("Resource storage unavailable");
        } else if (!parent.isDirectory() || Files.isSymbolicLink(parent.toPath()) || !parent.equals(parent.getCanonicalFile())) {
            throw new IOException("Resource storage must be an unlinked private directory");
        }
        return parent;
    }

    private static void validateTree(File root) throws IOException {
        validateTree(root, root, new HashSet<>(), new long[2], 0);
    }

    private static void validateTree(File root, File path, Set<String> seen, long[] totals, int depth) throws IOException {
        if (depth > 32 || Files.isSymbolicLink(path.toPath())
            || !path.getCanonicalFile().equals(path.getAbsoluteFile())) throw new IOException("Linked or deeply nested resources refused");
        if (!path.equals(root)) {
            String name = checkedName(root.toPath().relativize(path.toPath()).toString().replace(File.separatorChar, '/'));
            if (!seen.add(name.toLowerCase(Locale.ROOT)) || ++totals[0] > MAX_FILES)
                throw new IOException("Too many or ambiguous resource entries");
        }
        if (path.isDirectory()) {
            File[] children = path.listFiles();
            if (children == null) throw new IOException("Resource directory unreadable");
            for (File child : children) validateTree(root, child, seen, totals, depth + 1);
        } else {
            if (!Files.isRegularFile(path.toPath(), LinkOption.NOFOLLOW_LINKS)) throw new IOException("Special resource file refused");
            long length = path.length();
            if (length > MAX_FILE || length > MAX_TOTAL - totals[1]) throw new IOException("Resource size limit exceeded");
            totals[1] += length;
            try {
                Set<PosixFilePermission> permissions = Files.getPosixFilePermissions(path.toPath(), LinkOption.NOFOLLOW_LINKS);
                if (permissions.contains(PosixFilePermission.OWNER_EXECUTE) || permissions.contains(PosixFilePermission.GROUP_EXECUTE)
                    || permissions.contains(PosixFilePermission.OTHERS_EXECUTE)) throw new IOException("Executable resource file refused");
            } catch (UnsupportedOperationException ignored) { /* Windows host fixtures have no POSIX mode. */ }
            byte[] magic = new byte[4];
            try (InputStream input = new FileInputStream(path)) {
                int n = input.read(magic);
                if ((n >= 2 && ((magic[0] == 'M' && magic[1] == 'Z') || (magic[0] == '#' && magic[1] == '!')))
                    || (n == 4 && ((magic[0] == 0x7f && magic[1] == 'E' && magic[2] == 'L' && magic[3] == 'F')
                        || (magic[0] == (byte) 0xca && magic[1] == (byte) 0xfe && magic[2] == (byte) 0xba && magic[3] == (byte) 0xbe)
                        || (magic[0] == 'd' && magic[1] == 'e' && magic[2] == 'x' && magic[3] == '\n'))))
                    throw new IOException("Executable resource data refused");
            }
        }
    }

    static void extract(InputStream selected, File staging, Progress progress) throws IOException {
        String prefix = staging.getCanonicalPath() + File.separator;
        Set<String> seen = new HashSet<>();
        int count = 0;
        long total = 0;
        byte[] block = new byte[64 * 1024];
        try (ZipInputStream zipped = new ZipInputStream(new BufferedInputStream(selected))) {
            for (ZipEntry entry; (entry = zipped.getNextEntry()) != null; zipped.closeEntry()) {
                if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException("Import canceled");
                String name = checkedName(entry.getName());
                if (!seen.add(name.toLowerCase(Locale.ROOT))) throw new IOException("Duplicate ZIP path");
                if (++count > MAX_FILES) throw new IOException("Too many resource entries");
                File destination = new File(staging, name);
                if (!destination.getCanonicalPath().startsWith(prefix)) throw new IOException("ZIP path escaped staging");
                if (entry.isDirectory()) {
                    if (zipped.read() != -1) throw new IOException("Directory ZIP entries cannot contain data");
                    if (!destination.isDirectory() && !destination.mkdirs()) throw new IOException("Cannot create resource directory");
                    continue;
                }
                File directory = destination.getParentFile();
                if (!directory.isDirectory() && !directory.mkdirs()) throw new IOException("Cannot create resource directory");
                if (entry.getSize() > MAX_FILE) throw new IOException("Resource entry too large");
                long length = 0;
                try (FileOutputStream output = new FileOutputStream(destination)) {
                    for (int n; (n = zipped.read(block)) != -1;) {
                        if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException("Import canceled");
                        length += n;
                        total += n;
                        if (length > MAX_FILE || total > MAX_TOTAL) throw new IOException("Resource import size limit exceeded");
                        output.write(block, 0, n);
                    }
                    output.getFD().sync();
                }
                if ((count & 255) == 0) progress.update(count, total);
            }
        }
        if (count == 0) throw new IOException("Empty ZIP");
        progress.update(count, total);
    }

    static String checkedName(String raw) throws IOException {
        String name = raw.endsWith("/") ? raw.substring(0, raw.length() - 1) : raw;
        if (name.isEmpty() || name.length() > 512 || name.startsWith("/") || name.contains("\\") || name.contains(":") || name.indexOf('\0') >= 0) throw new IOException("Unsafe ZIP path");
        String[] parts = name.split("/", -1);
        if (parts.length > 32) throw new IOException("ZIP nesting limit exceeded");
        for (String part : parts) {
            String lower = part.toLowerCase(Locale.ROOT);
            if (part.isEmpty() || part.equals(".") || part.equals("..") || part.endsWith(".") || part.endsWith(" ")
                || lower.equals("accounts.json") || lower.equals("secrets.json") || lower.equals(".secrets")
                || lower.equals("account-session.lock") || lower.equals("saves") || lower.equals("worlds")
                || lower.equals(".secrets.json") || lower.equals(".env") || lower.equals("tokens.json") || lower.equals("credentials.json")
                || lower.equals("credentials") || lower.equals(".git") || lower.equals(".local")
                || lower.equals("horizon-data.bin") || lower.endsWith(".log")
                || lower.endsWith(".exe") || lower.endsWith(".dll") || lower.endsWith(".so")
                || lower.endsWith(".jar") || lower.endsWith(".class") || lower.endsWith(".dex")
                || lower.endsWith(".apk") || lower.endsWith(".bat") || lower.endsWith(".cmd")
                || lower.endsWith(".ps1") || lower.endsWith(".sh")) throw new IOException("Private or executable data is not a resource import");
        }
        return name;
    }

    static void validate(File root) throws IOException, JSONException {
        if (!root.isDirectory() || Files.isSymbolicLink(root.toPath())) throw new IOException("No prepared resource folder");
        JSONObject manifest = object(new File(root, "horizon-resources.json"), 8 * 1024 * 1024);
        if (manifest.getInt("schema") != 7 || !manifest.getString("minecraft").equals("26.3")
            || !manifest.getString("client_sha256").equals("4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d")
            || !manifest.getString("server_sha256").equals("a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6")) throw new IOException("Unsupported resource version");
        if (object(new File(root, "horizon-prepare.json"), 4096).getInt("output_version") != 5) throw new IOException("Unsupported resource preparation version");
        for (String name : CORE) {
            File file = new File(root, name);
            if (!file.isFile() || Files.isSymbolicLink(file.toPath()) || file.length() == 0 || file.length() > MAX_FILE) throw new IOException("Incomplete prepared resources");
        }
        for (String[] item : new String[][] {
            {"facts_sha256", "facts.json"}, {"block_tags_sha256", "block-tags.json"},
            {"model_states_sha256", "model-states.json"}, {"collision_sha256", "cached-collision.nbt"}
        }) verifyHash(new File(root, item[1]), manifest.getString(item[0]));
        for (String category : new String[] {"health_files_sha256", "motion_files_sha256", "render_files_sha256"}) {
            JSONObject hashes = manifest.getJSONObject(category);
            if (hashes.length() < 1 || hashes.length() > 64) throw new IOException("Invalid resource hash list");
            for (Iterator<String> keys = hashes.keys(); keys.hasNext();) {
                String name = keys.next();
                if (name.contains("/") || !checkedName(name).equals(name)) throw new IOException("Unsafe manifest file");
                verifyHash(new File(root, name), hashes.getString(name));
            }
        }
        File assets = new File(root, "assets/minecraft");
        if (!assets.isDirectory() || Files.isSymbolicLink(assets.toPath())) throw new IOException("Missing game artwork/assets");
        for (String name : new String[] {"assets/minecraft/font/unifont.zip", "assets/pack.mcmeta", "assets/minecraft/sounds.json", "assets/minecraft/resourcepacks/programmer_art.zip", "assets/minecraft/resourcepacks/high_contrast.zip"}) {
            File file = new File(root, name);
            if (!file.isFile() || Files.isSymbolicLink(file.toPath()) || file.length() == 0) throw new IOException("Missing prepared game assets");
        }
        Integer dimension = null;
        for (int face = 0; face < 6; face++) {
            File file = new File(root, "assets/minecraft/textures/gui/title/background/panorama_" + face + ".png");
            byte[] header = new byte[24];
            try (FileInputStream input = new FileInputStream(file)) {
                if (input.read(header) != 24) throw new IOException("Missing title panorama");
            }
            java.nio.ByteBuffer bytes = java.nio.ByteBuffer.wrap(header).order(java.nio.ByteOrder.BIG_ENDIAN);
            if (bytes.getLong(0) != 0x89504e470d0a1a0aL || bytes.getInt(12) != 0x49484452) throw new IOException("Invalid panorama image");
            int width = bytes.getInt(16), height = bytes.getInt(20);
            if (width <= 1 || width != height || (dimension != null && dimension != width)) throw new IOException("Incomplete title panorama");
            dimension = width;
        }
        if (!new File(root, "assets/minecraft/textures/gui/title/background/panorama_overlay.png").isFile()) throw new IOException("Missing title panorama overlay");
    }

    private static JSONObject object(File file, int limit) throws IOException, JSONException {
        if (!file.isFile() || Files.isSymbolicLink(file.toPath()) || file.length() < 2 || file.length() > limit) throw new IOException("Missing resource manifest");
        return new JSONObject(new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8));
    }

    private static void verifyHash(File file, String expected) throws IOException {
        if (!expected.matches("[0-9a-f]{64}") || !file.isFile() || Files.isSymbolicLink(file.toPath()) || file.length() > MAX_FILE) throw new IOException("Invalid resource checksum");
        try {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            byte[] block = new byte[64 * 1024];
            try (InputStream input = new BufferedInputStream(new FileInputStream(file))) {
                for (int n; (n = input.read(block)) != -1;) sha.update(block, 0, n);
            }
            StringBuilder actual = new StringBuilder(64);
            for (byte b : sha.digest()) actual.append(String.format(Locale.ROOT, "%02x", b & 255));
            if (!actual.toString().equals(expected)) throw new IOException("Resource checksum mismatch");
        } catch (NoSuchAlgorithmException impossible) { throw new IOException("SHA-256 unavailable"); }
    }

    private static void findManifests(File root, List<File> found, int depth) throws IOException {
        if (depth > 6) return;
        File manifest = new File(root, "horizon-resources.json");
        if (manifest.isFile()) { found.add(manifest); return; }
        File[] children = root.listFiles();
        if (children == null) throw new IOException("Resource directory unreadable");
        for (File child : children) if (child.isDirectory()) findManifests(child, found, depth + 1);
    }

    private static void move(File from, File to) throws IOException {
        Files.move(from.toPath(), to.toPath(), StandardCopyOption.ATOMIC_MOVE);
    }

    private static void removeOwned(File path, File parent) throws IOException {
        if (!path.exists()) return;
        String prefix = parent.getCanonicalPath() + File.separator;
        if (!path.getCanonicalPath().startsWith(prefix) || !(path.getName().matches("\\.(import|prepare|previous)-[0-9a-f-]{36}"))) throw new IOException("Cleanup outside owned import refused");
        removeTree(path);
    }

    private static void removeTree(File path) throws IOException {
        if (Files.isSymbolicLink(path.toPath())) throw new IOException("Linked import refused");
        if (path.isDirectory()) {
            File[] children = path.listFiles();
            if (children == null) throw new IOException("Import cleanup failed");
            for (File child : children) removeTree(child);
        }
        if (!path.delete()) throw new IOException("Import cleanup failed");
    }
}
