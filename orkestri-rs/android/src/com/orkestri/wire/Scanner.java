package com.orkestri.wire;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.ImageFormat;
import android.graphics.Matrix;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.media.Image;
import android.media.ImageReader;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.Surface;
import android.view.TextureView;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.DecodeHintType;
import com.google.zxing.MultiFormatReader;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.Result;
import com.google.zxing.common.HybridBinarizer;

import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumMap;
import java.util.Map;

/// The back camera's picture in a TextureView, each frame read for a QR code (ZXing) until one is found.
final class Scanner extends TextureView implements TextureView.SurfaceTextureListener {
    interface Found { void found(String text); }

    private static final int W = 1280, H = 720;
    private final Found found;
    private HandlerThread thread;
    private Handler handler;
    private CameraDevice camera;
    private ImageReader reader;
    private boolean wanted, done;
    private final MultiFormatReader qr = new MultiFormatReader();

    Scanner(Context c, Found found) {
        super(c);
        this.found = found;
        Map<DecodeHintType, Object> hints = new EnumMap<>(DecodeHintType.class);
        hints.put(DecodeHintType.POSSIBLE_FORMATS, Collections.singletonList(BarcodeFormat.QR_CODE));
        hints.put(DecodeHintType.TRY_HARDER, Boolean.TRUE);
        qr.setHints(hints);
        setSurfaceTextureListener(this);
    }

    /// Starts once the view has its surface (and the camera permission is there).
    void start() {
        wanted = true;
        done = false;
        if (isAvailable()) open();
    }

    void stop() {
        wanted = false;
        if (camera != null) camera.close();
        camera = null;
        if (reader != null) reader.close();
        reader = null;
        if (thread != null) thread.quitSafely();
        thread = null;
    }

    @SuppressLint("MissingPermission")
    private void open() {
        if (camera != null || !wanted) return;
        try {
            CameraManager cm = getContext().getSystemService(CameraManager.class);
            String id = null;
            for (String c : cm.getCameraIdList()) {
                Integer facing = cm.getCameraCharacteristics(c).get(CameraCharacteristics.LENS_FACING);
                if (facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) { id = c; break; }
            }
            if (id == null && cm.getCameraIdList().length > 0) id = cm.getCameraIdList()[0];
            if (id == null) return;
            thread = new HandlerThread("qr");
            thread.start();
            handler = new Handler(thread.getLooper());
            reader = ImageReader.newInstance(W, H, ImageFormat.YUV_420_888, 2);
            reader.setOnImageAvailableListener(this::frame, handler);
            cm.openCamera(id, new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice d) {
                    if (!wanted) { d.close(); return; }
                    camera = d;
                    session();
                }
                @Override public void onDisconnected(CameraDevice d) { d.close(); camera = null; }
                @Override public void onError(CameraDevice d, int e) { d.close(); camera = null; }
            }, handler);
        } catch (Exception ignored) {
        }
    }

    private void session() {
        try {
            SurfaceTexture st = getSurfaceTexture();
            st.setDefaultBufferSize(W, H);
            Surface view = new Surface(st);
            fill();
            final CaptureRequest.Builder b = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            b.addTarget(view);
            b.addTarget(reader.getSurface());
            b.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
            camera.createCaptureSession(Arrays.asList(view, reader.getSurface()), new CameraCaptureSession.StateCallback() {
                @Override public void onConfigured(CameraCaptureSession s) {
                    try { s.setRepeatingRequest(b.build(), null, handler); } catch (Exception ignored) {}
                }
                @Override public void onConfigureFailed(CameraCaptureSession s) {}
            }, handler);
        } catch (Exception ignored) {
        }
    }

    /// The picture fills the view (cropped, not stretched): the camera's frame is landscape, the phone upright.
    private void fill() {
        post(() -> {
            float w = getWidth(), h = getHeight(), bw = H, bh = W;
            float s = Math.max(w / bw, h / bh);
            Matrix m = new Matrix();
            m.setScale(bw * s / w, bh * s / h, w / 2, h / 2);
            setTransform(m);
        });
    }

    private void frame(ImageReader r) {
        Image img = r.acquireLatestImage();
        if (img == null) return;
        try {
            if (done) return;
            Image.Plane y = img.getPlanes()[0];
            ByteBuffer buf = y.getBuffer();
            int stride = y.getRowStride(), w = img.getWidth(), h = img.getHeight();
            byte[] data = new byte[stride * h];
            buf.get(data, 0, Math.min(buf.remaining(), data.length));
            PlanarYUVLuminanceSource src = new PlanarYUVLuminanceSource(data, stride, h, 0, 0, w, h, false);
            Result res = qr.decodeWithState(new BinaryBitmap(new HybridBinarizer(src)));
            done = true;
            final String text = res.getText();
            post(() -> found.found(text));
        } catch (Exception ignored) {
            // No code in this frame.
        } finally {
            qr.reset();
            img.close();
        }
    }

    @Override public void onSurfaceTextureAvailable(SurfaceTexture s, int w, int h) { if (wanted) open(); }
    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture s, int w, int h) { fill(); }
    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture s) { stop(); return true; }
    @Override public void onSurfaceTextureUpdated(SurfaceTexture s) {}
}
