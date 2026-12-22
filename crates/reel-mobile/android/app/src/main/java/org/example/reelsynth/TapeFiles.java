package org.example.reelsynth;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.provider.DocumentsProvider;
import android.webkit.MimeTypeMap;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.util.Locale;

/**
 * reelsynth as a place in the Files app, to copy tapes, sounds and exports in and out. Only
 * the system's own file screens may ask (the permission in the manifest). A document's id is its
 * path under the folder shown.
 */
public class TapeFiles extends DocumentsProvider {
    private static final String TOP = "/";
    private static final String[] ROOT = {
        Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_TITLE, Root.COLUMN_SUMMARY,
        Root.COLUMN_ICON, Root.COLUMN_FLAGS,
    };
    private static final String[] DOCUMENT = {
        Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
        Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED, Document.COLUMN_FLAGS,
    };

    @Override
    public boolean onCreate() {
        return true;
    }

    private File base() throws FileNotFoundException {
        try {
            File base = new File(getContext().getFilesDir(), "reelsynth").getCanonicalFile();
            base.mkdirs();
            return base;
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
    }

    private File file(String id) throws FileNotFoundException {
        File base = base();
        try {
            File f = new File(base, id).getCanonicalFile();
            if (f.equals(base) || f.toPath().startsWith(base.toPath())) return f;
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
        throw new FileNotFoundException(id);
    }

    private String id(File f) throws FileNotFoundException {
        return TOP + base().toPath().relativize(f.toPath());
    }

    private static String type(File f) {
        if (f.isDirectory()) return Document.MIME_TYPE_DIR;
        String name = f.getName();
        String end = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(end);
        return type == null ? "application/octet-stream" : type;
    }

    private void add(MatrixCursor to, File f) throws FileNotFoundException {
        boolean top = f.equals(base());
        int flags = f.isDirectory() ? Document.FLAG_DIR_SUPPORTS_CREATE : Document.FLAG_SUPPORTS_WRITE;
        if (!top) flags |= Document.FLAG_SUPPORTS_DELETE | Document.FLAG_SUPPORTS_RENAME;
        to.newRow()
                .add(Document.COLUMN_DOCUMENT_ID, id(f))
                .add(Document.COLUMN_DISPLAY_NAME, f.getName())
                .add(Document.COLUMN_MIME_TYPE, type(f))
                .add(Document.COLUMN_SIZE, f.isDirectory() ? null : f.length())
                .add(Document.COLUMN_LAST_MODIFIED, f.lastModified())
                .add(Document.COLUMN_FLAGS, flags);
    }

    @Override
    public Cursor queryRoots(String[] columns) {
        MatrixCursor out = new MatrixCursor(columns == null ? ROOT : columns);
        out.newRow()
                .add(Root.COLUMN_ROOT_ID, "reelsynth")
                .add(Root.COLUMN_DOCUMENT_ID, TOP)
                .add(Root.COLUMN_TITLE, getContext().getString(R.string.app_name))
                .add(Root.COLUMN_SUMMARY, getContext().getString(R.string.files))
                .add(Root.COLUMN_ICON, R.mipmap.ic_launcher)
                .add(Root.COLUMN_FLAGS,
                        Root.FLAG_LOCAL_ONLY | Root.FLAG_SUPPORTS_CREATE | Root.FLAG_SUPPORTS_IS_CHILD);
        return out;
    }

    @Override
    public Cursor queryDocument(String id, String[] columns) throws FileNotFoundException {
        File f = file(id);
        if (!f.exists()) throw new FileNotFoundException(id);
        MatrixCursor out = new MatrixCursor(columns == null ? DOCUMENT : columns);
        add(out, f);
        return out;
    }

    @Override
    public Cursor queryChildDocuments(String parent, String[] columns, String order)
            throws FileNotFoundException {
        MatrixCursor out = new MatrixCursor(columns == null ? DOCUMENT : columns);
        File[] inside = file(parent).listFiles();
        if (inside != null) for (File f : inside) add(out, f);
        out.setNotificationUri(getContext().getContentResolver(), children(parent));
        return out;
    }

    private android.net.Uri children(String parent) {
        return DocumentsContract.buildChildDocumentsUri(
                getContext().getPackageName() + ".files", parent);
    }

    private void changed(File f) throws FileNotFoundException {
        getContext().getContentResolver().notifyChange(children(id(f.getParentFile())), null);
    }

    @Override
    public boolean isChildDocument(String parent, String id) {
        try {
            return file(id).toPath().startsWith(file(parent).toPath());
        } catch (FileNotFoundException e) {
            return false;
        }
    }

    @Override
    public ParcelFileDescriptor openDocument(String id, String mode, CancellationSignal signal)
            throws FileNotFoundException {
        return ParcelFileDescriptor.open(file(id), ParcelFileDescriptor.parseMode(mode));
    }

    private static File free(File folder, String name) {
        int dot = name.lastIndexOf('.');
        String stem = dot > 0 ? name.substring(0, dot) : name;
        String end = dot > 0 ? name.substring(dot) : "";
        File f = new File(folder, name);
        for (int n = 2; f.exists(); n++) f = new File(folder, stem + " " + n + end);
        return f;
    }

    private static String plain(String name) {
        return name.replace('/', '_');
    }

    @Override
    public String createDocument(String parent, String type, String name)
            throws FileNotFoundException {
        File f = file(id(free(file(parent), plain(name))));
        try {
            boolean made = type.equals(Document.MIME_TYPE_DIR) ? f.mkdir() : f.createNewFile();
            if (!made) throw new FileNotFoundException(name);
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
        changed(f);
        return id(f);
    }

    @Override
    public String renameDocument(String id, String name) throws FileNotFoundException {
        File from = file(id);
        File to = file(id(free(from.getParentFile(), plain(name))));
        if (!from.renameTo(to)) throw new FileNotFoundException(id);
        changed(to);
        return id(to);
    }

    @Override
    public void deleteDocument(String id) throws FileNotFoundException {
        File f = file(id);
        if (f.equals(base()) || !delete(f)) throw new FileNotFoundException(id);
        changed(f);
        revokeDocumentPermission(id);
    }

    private static boolean delete(File f) {
        File[] inside = java.nio.file.Files.isSymbolicLink(f.toPath()) ? null : f.listFiles();
        if (inside != null) for (File each : inside) if (!delete(each)) return false;
        return f.delete();
    }

    @Override
    public String getDocumentType(String id) throws FileNotFoundException {
        return type(file(id));
    }
}
