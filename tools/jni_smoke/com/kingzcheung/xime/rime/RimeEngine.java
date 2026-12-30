package com.kingzcheung.xime.rime;

/** 最小 JNI 冒烟：验证 library 加载与 session/input 往返。 */
public final class RimeEngine {
    static {
        System.loadLibrary("xime_jni");
    }

    public native boolean nativeCreateSession();
    public native boolean nativeHasSession();
    public native boolean nativeSetInput(String input);
    public native String nativeGetInput();
    public native String[] nativeGetCandidates();
    public native boolean nativeProcessKey(int keycode, int mask);
    public native String nativeCommit();
    public native RimeComposition nativeGetComposition();
    public native RimeProcessResult nativeProcessKeyAndGetResult(int keycode, int mask);
    public native void nativeInitialize(String userDataDir, String sharedDataDir);
    public native boolean nativeSetUserConfigString(String key, String value);
    public native boolean nativeSyncUserData();
    public native boolean nativeDeploy(boolean fullCheck);
    public native String[] nativeGetAvailableSchemas();
    public native String nativeGetSchemaString(String schemaId, String key);
    public native String[] nativeGetSchemaList(String schemaId, String key);
    public native boolean nativeSwitchSchema(String schemaId);
    public native String nativeGetCurrentSchema();
    public native void nativeSetOption(String option, boolean value);
    public native String[][] nativeBypassLookup(String input, int maxCount);
    public native String nativeReadUserDictText(String dictName);
    public native int nativeExportUserDict(String dictName, String textFilePath);
    public native int nativeImportUserDict(String dictName, String textFilePath);
    public native String nativeLookupText(String text);
    public native String nativeGetUserConfigString(String key);
    public native boolean nativeT9Memorize(String text, String pinyin);
    public native String nativeT9GetRemainingDigits();
    public native String nativeT9GetFirstSyllableOptions(String digits, int maxResults);
    public native boolean nativeT9SelectCandidate(String pinyin, String text, int textLength);
    public native boolean nativeT9SelectPinyinDirect(String pinyin, int digitLength);
    public native String nativeT9GetLeftPanelState();
    public native int nativeT9GetAndConsumeUndoneRightCommitCount();
    public native void nativeT9FlushRimeInput();
    public native boolean nativeT9Forget(String text, String pinyin);
    public native boolean nativeDestroy();

    public static void main(String[] args) {
        if (!com.kingzcheung.xime.correction.CorrectionNative.smoke()) {
            throw new RuntimeException("CorrectionNative smoke failed");
        }
        RimeEngine engine = new RimeEngine();
        String tempDir = System.getProperty("java.io.tmpdir") + "/xime-jni-smoke";
        new java.io.File(tempDir).mkdirs();
        engine.nativeInitialize(tempDir, tempDir);
        try (java.io.FileWriter writer = new java.io.FileWriter(tempDir + "/xime.schema.yaml")) {
            writer.write("schema:\n  schema_id: xime\n  name: Xime\n  dependencies:\n    - base\ntranslator:\n  dictionary: smoke\n");
            try (java.io.FileWriter dict = new java.io.FileWriter(tempDir + "/smoke.dict.yaml")) {
                dict.write("---\nname: smoke\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n");
            }
            try (java.io.FileWriter t9 = new java.io.FileWriter(tempDir + "/t9.schema.yaml")) {
                t9.write("schema:\n  schema_id: t9\n  name: T9\nengine:\n  processors:\n    - t9_processor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - script_translator\ntranslator:\n  dictionary: smoke\n");
            }
            try (java.io.FileWriter defaults = new java.io.FileWriter(tempDir + "/default.yaml")) {
                defaults.write("config_version: '1'\nschema_list:\n  - schema: xime\n  - schema: t9\n");
            }
        } catch (java.io.IOException error) {
            throw new AssertionError(error);
        }
        if (!engine.nativeCreateSession()) {
            throw new AssertionError("create session failed");
        }
        if (!engine.nativeHasSession()) {
            throw new AssertionError("session missing");
        }
        if (!engine.nativeSetInput("nihao")) {
            throw new AssertionError("setInput failed");
        }
        String input = engine.nativeGetInput();
        if (!"nihao".equals(input)) {
            throw new AssertionError("input mismatch: " + input);
        }
        engine.nativeSetInput("");
        if (!engine.nativeProcessKey('n', 0) || !engine.nativeProcessKey('i', 0)) {
            throw new AssertionError("processKey failed");
        }
        if (!"ni".equals(engine.nativeGetInput())) {
            throw new AssertionError("processKey input mismatch");
        }
        if (!"".equals(engine.nativeCommit())) {
            throw new AssertionError("commit should be empty before selection");
        }
        engine.nativeSetInput("ni");
        engine.nativeSetOption("ascii_mode", true);
        RimeComposition composition = engine.nativeGetComposition();
        if (composition == null || composition.candidates == null) {
            throw new AssertionError("composition missing");
        }
        if (!"ni".equals(composition.input) || !"ni".equals(composition.preedit)) {
            throw new AssertionError("composition input/preedit mismatch");
        }
        if (composition.caretPos != 2 || composition.preeditCursorPos != 2) {
            throw new AssertionError("composition caret mismatch");
        }
        if (!"".equals(composition.committedText)) {
            throw new AssertionError("composition committed mismatch: " + composition.committedText);
        }
        if (!composition.isAsciiMode) {
            throw new AssertionError("composition ascii mode mismatch");
        }
        RimeProcessResult result = engine.nativeProcessKeyAndGetResult('x', 0);
        if (result == null || result.candidates == null) {
            throw new AssertionError("process result missing");
        }
        if (!"nix".equals(result.inputText)) {
            throw new AssertionError("process result input mismatch: " + result.inputText);
        }
        String[] candidates = engine.nativeGetCandidates();
        if (candidates == null) {
            throw new AssertionError("candidates null");
        }
        if (!engine.nativeSetUserConfigString("smoke", "ok")) {
            throw new AssertionError("set config failed");
        }
        if (!engine.nativeSyncUserData()) {
            throw new AssertionError("sync user data failed");
        }
        if (!new java.io.File(tempDir, "user.yaml").isFile()
                || !new java.io.File(tempDir, "installation.yaml").isFile()) {
            throw new AssertionError("sync output files missing");
        }
        engine.nativeInitialize(tempDir, tempDir);
        if (!"ok".equals(engine.nativeGetUserConfigString("smoke"))) {
            throw new AssertionError("config not restored on initialize");
        }
        if (!engine.nativeDeploy(true)) {
            throw new AssertionError("deploy failed");
        }
        engine.nativeSwitchSchema("xime");
        engine.nativeSetInput("ni");
        String[] typed = engine.nativeGetCandidates();
        boolean typedFound = false;
        for (String candidate : typed) {
            typedFound |= "你".equals(candidate);
        }
        if (!typedFound) {
            throw new AssertionError("deployed dictionary produced no candidates");
        }
        engine.nativeSetInput("");
        engine.nativeProcessKey('n', 0);
        engine.nativeProcessKey('i', 0);
        if (engine.nativeGetCandidates().length == 0) {
            throw new AssertionError("processKey produced no candidates");
        }
        engine.nativeProcessKey(' ', 0);
        if (!"你".equals(engine.nativeGetComposition().committedText)) {
            throw new AssertionError("space did not commit first candidate");
        }
        if (!"".equals(engine.nativeGetComposition().committedText)) {
            throw new AssertionError("committed text repeated");
        }
        String userDict = engine.nativeReadUserDictText("smoke");
        if (userDict == null || !userDict.contains("你")) {
            throw new AssertionError("userdb text missing learned word");
        }
        int exported = engine.nativeExportUserDict("smoke", tempDir + "/smoke-userdb.txt");
        if (exported <= 0) {
            throw new AssertionError("userdb export failed");
        }
        try (java.io.FileWriter dict = new java.io.FileWriter(tempDir + "/imported-userdict.txt")) {
            dict.write("ni \t你\tc=0 d=0 t=0\n");
        } catch (java.io.IOException error) {
            throw new AssertionError(error);
        }
        if (engine.nativeImportUserDict("imported", tempDir + "/imported-userdict.txt") != 1) {
            throw new AssertionError("userdb import failed");
        }
        if (!engine.nativeReadUserDictText("imported").contains("你")) {
            throw new AssertionError("imported userdb missing word");
        }
        if (!"ni".equals(engine.nativeLookupText("你"))) {
            throw new AssertionError("reverse lookup text failed");
        }
        String[][] bypass = engine.nativeBypassLookup("ni", 10);
        if (bypass == null || bypass.length == 0 || !"你".equals(bypass[0][0])) {
            throw new AssertionError("bypass lookup failed");
        }
        String[] schemas = engine.nativeGetAvailableSchemas();
        if (schemas == null) {
            throw new AssertionError("schemas null");
        }
        boolean found = false;
        for (String schema : schemas) {
            found |= "xime".equals(schema);
        }
        if (!found) {
            throw new AssertionError("xime schema missing");
        }
        if (!engine.nativeSwitchSchema("xime")
                || !"xime".equals(engine.nativeGetCurrentSchema())) {
            throw new AssertionError("switch schema failed");
        }
        if (!"Xime".equals(engine.nativeGetSchemaString("xime", "schema/name"))) {
            throw new AssertionError("schema string mismatch");
        }
        if (!engine.nativeSwitchSchema("t9")
                || !"t9".equals(engine.nativeGetCurrentSchema())) {
            throw new AssertionError("switch t9 schema failed");
        }
        // T9 异步 flush 模型：按键只标记 pending，flush 后才更新引擎输入。
        engine.nativeProcessKey('6', 0);
        engine.nativeProcessKey('4', 0);
        engine.nativeT9FlushRimeInput();
        if (!"64".equals(engine.nativeT9GetRemainingDigits())) {
            throw new AssertionError("t9 remaining digits mismatch: "
                    + engine.nativeT9GetRemainingDigits());
        }
        if (engine.nativeT9GetFirstSyllableOptions("64", 5) == null) {
            throw new AssertionError("t9 syllable options missing");
        }
        if (!engine.nativeT9SelectPinyinDirect("ni", 2)) {
            throw new AssertionError("t9 pinyin direct failed");
        }
        engine.nativeT9FlushRimeInput();
        if (!"ni".equals(engine.nativeGetInput())) {
            throw new AssertionError("t9 pinyin direct input mismatch: " + engine.nativeGetInput());
        }
        engine.nativeSetInput("");
        engine.nativeT9SelectCandidate("ni", "你", 1);
        if (engine.nativeT9GetLeftPanelState() == null) {
            throw new AssertionError("t9 panel state missing");
        }
        if (engine.nativeT9GetAndConsumeUndoneRightCommitCount() != 0) {
            throw new AssertionError("t9 undone count mismatch");
        }
        engine.nativeT9FlushRimeInput();
        if (!engine.nativeT9Memorize("你", "ni")) {
            throw new AssertionError("t9 memorize failed");
        }
        // 不可解析拼音回退数字词库（参考 t9_digit.userdb 路径）。
        if (!engine.nativeT9Memorize("符号", "xyzq")) {
            throw new AssertionError("t9 fallback memorize failed");
        }
        if (!new java.io.File(tempDir, "t9_digit.userdb").exists()) {
            throw new AssertionError("t9 digit userdb missing");
        }
        if (!engine.nativeT9Forget("你", "ni")) {
            throw new AssertionError("t9 forget failed");
        }
        String[] dependencies = engine.nativeGetSchemaList("xime", "schema/dependencies");
        if (dependencies == null || dependencies.length != 1 || !"base".equals(dependencies[0])) {
            throw new AssertionError("schema list mismatch");
        }
        engine.nativeDestroy();
        if (engine.nativeHasSession()) {
            throw new AssertionError("session not destroyed");
        }
        System.out.println("jni smoke ok");
    }
}
