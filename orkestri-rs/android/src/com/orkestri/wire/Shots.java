package com.orkestri.wire;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/// Where the camera app writes a photo the page asked for ("Tirar foto"): the app's cache, never the gallery.
public final class Shots extends ContentProvider {
    static File dir(android.content.Context c) {
        File d = new File(c.getCacheDir(), "shots");
        d.mkdirs();
        return d;
    }

    static Uri uri(File f) {
        return Uri.parse("content://com.orkestri.wire.shots/" + f.getName());
    }

    private File file(Uri u) {
        return new File(dir(getContext()), new File(u.getLastPathSegment()).getName());
    }

    @Override public boolean onCreate() { return true; }

    @Override public ParcelFileDescriptor openFile(Uri u, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(file(u), ParcelFileDescriptor.parseMode(mode));
    }

    @Override public Cursor query(Uri u, String[] cols, String sel, String[] args, String order) {
        File f = file(u);
        MatrixCursor c = new MatrixCursor(new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE });
        c.addRow(new Object[] { f.getName(), f.length() });
        return c;
    }

    @Override public String getType(Uri u) { return "image/jpeg"; }
    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
