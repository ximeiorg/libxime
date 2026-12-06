package com.kingzcheung.xime.correction;

/** 最小 JNI 冒烟：验证 CorrectionNative 的 7 个 native 入口可解析。 */
public final class CorrectionNative {
    static {
        System.loadLibrary("xime_jni");
    }

    private native void nativeSetLogFile(String path);
    private native void nativeSetTaps(byte[] letters, float[] offX, float[] offY);
    private native void nativeClearTaps();
    private native void nativeSetChannelParams(float sigmaX, float sigmaY);
    private native void nativeSetEnabled(boolean enabled);
    private native void nativeSetModelPaths(String channelPath, String codeTablePath);
    private native boolean nativeEnsureCorrectedSchemaPatch(String schema, String userDataDir);

    private CorrectionNative() {}

    public static boolean smoke() {
        CorrectionNative nativeApi = new CorrectionNative();
        nativeApi.nativeSetLogFile("");
        nativeApi.nativeSetTaps(new byte[] {'a'}, new float[] {0.0f}, new float[] {0.0f});
        nativeApi.nativeClearTaps();
        nativeApi.nativeSetChannelParams(1.0f, 1.0f);
        nativeApi.nativeSetEnabled(true);
        nativeApi.nativeSetModelPaths("", "");
        String dir = System.getProperty("java.io.tmpdir");
        return nativeApi.nativeEnsureCorrectedSchemaPatch("xime", dir);
    }
}
