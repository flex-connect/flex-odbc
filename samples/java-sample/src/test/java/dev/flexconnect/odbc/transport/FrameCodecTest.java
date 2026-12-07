package dev.flexconnect.odbc.transport;

import org.junit.jupiter.api.Test;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

/** Frame conformance vector tests for {@link FrameCodec}. */
class FrameCodecTest {
    @Test
    void conformanceVectorLengthRoundTrips() throws IOException {
        Map<String, String> vectorCase = conformanceCase("length");
        assertEquals("roundtrip", vectorCase.get("expect"));
        byte[] payload = hexBytes(vectorCase.get("payload_hex"));
        byte[] wire = hexBytes(vectorCase.get("wire_hex"));

        assertArrayEquals(payload, FrameCodec.read(new ByteArrayInputStream(wire)));
        assertArrayEquals(wire, encode(payload));
    }

    @Test
    void conformanceVectorEndiannessRoundTrips() throws IOException {
        Map<String, String> vectorCase = conformanceCase("endianness");
        assertEquals("roundtrip", vectorCase.get("expect"));
        byte[] payload = hexBytes(vectorCase.get("payload_hex"));
        byte[] wire = hexBytes(vectorCase.get("wire_hex"));

        assertEquals(256, payload.length);
        int prefix = (wire[0] & 0xFF)
            | ((wire[1] & 0xFF) << 8)
            | ((wire[2] & 0xFF) << 16)
            | ((wire[3] & 0xFF) << 24);
        assertEquals(256, prefix);

        assertArrayEquals(payload, FrameCodec.read(new ByteArrayInputStream(wire)));
        assertArrayEquals(wire, encode(payload));
    }

    @Test
    void conformanceVectorEmptyFrameIsRejected() throws IOException {
        Map<String, String> vectorCase = conformanceCase("empty-frame");
        assertEquals("reject-empty", vectorCase.get("expect"));

        // null is this codec's rejection sentinel; the call must not throw.
        assertNull(FrameCodec.read(new ByteArrayInputStream(
            hexBytes(vectorCase.get("wire_hex")))));
    }

    @Test
    void conformanceVectorOversizeIsRejected() throws IOException {
        Map<String, String> vectorCase = conformanceCase("64-mib-oversize");
        assertEquals("reject-too-large", vectorCase.get("expect"));

        // null is this codec's rejection sentinel; the call must not throw.
        assertNull(FrameCodec.read(new ByteArrayInputStream(
            hexBytes(vectorCase.get("wire_hex")))));
    }

    @Test
    void conformanceVectorTruncatedFrameIsRejected() throws IOException {
        Map<String, String> vectorCase = conformanceCase("truncated-frame");
        assertEquals("reject-truncated", vectorCase.get("expect"));

        // null is this codec's rejection sentinel; the call must not throw.
        assertNull(FrameCodec.read(new ByteArrayInputStream(
            hexBytes(vectorCase.get("wire_hex")))));
    }

    private static byte[] encode(byte[] payload) throws IOException {
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        FrameCodec.write(output, payload);
        return output.toByteArray();
    }

    /**
     * Reads one case from the frozen, flat conformance vector. There is no JSON
     * dependency in this project, so this finds the named case object and pulls
     * its string fields.
     */
    private static Map<String, String> conformanceCase(String name) throws IOException {
        String json = Files.readString(vectorPath());
        int start = json.indexOf("\"name\": \"" + name + "\"");
        if (start < 0) {
            throw new IllegalStateException("missing vector case " + name);
        }
        int end = json.indexOf('}', start);
        String object = json.substring(start, end);

        Map<String, String> fields = new HashMap<>();
        fields.put("name", name);
        fields.put("expect", stringField(object, "expect"));
        fields.put("wire_hex", stringField(object, "wire_hex"));
        String payload = optionalStringField(object, "payload_hex");
        if (payload != null) {
            fields.put("payload_hex", payload);
        }
        return fields;
    }

    private static String stringField(String object, String field) {
        String value = optionalStringField(object, field);
        if (value == null) {
            throw new IllegalStateException("missing " + field + " in " + object);
        }
        return value;
    }

    private static String optionalStringField(String object, String field) {
        Matcher matcher = Pattern.compile(
            "\"" + field + "\"\\s*:\\s*\"([^\"]*)\"").matcher(object);
        return matcher.find() ? matcher.group(1) : null;
    }

    private static Path vectorPath() {
        Path directory = Path.of(System.getProperty("user.dir")).toAbsolutePath();
        while (directory != null) {
            Path candidate = directory.resolve("test-data/frame-conformance-vector.json");
            if (Files.exists(candidate)) {
                return candidate;
            }
            directory = directory.getParent();
        }
        throw new IllegalStateException(
            "frame conformance vector not found above " + System.getProperty("user.dir"));
    }

    private static byte[] hexBytes(String hex) {
        if (hex.length() % 2 != 0) {
            throw new IllegalArgumentException("odd hex digit count: " + hex);
        }
        byte[] bytes = new byte[hex.length() / 2];
        for (int i = 0; i < bytes.length; i++) {
            bytes[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
        }
        return bytes;
    }
}
