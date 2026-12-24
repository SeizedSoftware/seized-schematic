// The other end of `java_source.rs` (ADR-0183): answers SQL queries through a Java database
// driver. Every line of the conversation is Base64, so that no text can break it: the URL, the
// user and the password come first, then one query a line. An answer is "- message", or "+"
// followed by a line of column names, a line for each row, and an empty line.

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.ResultSet;
import java.sql.ResultSetMetaData;
import java.sql.Statement;
import java.util.Base64;
import java.util.Properties;

public class DataSource {
    private static BufferedReader in;
    private static PrintStream out;

    public static void main(String[] args) throws Exception {
        in = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.US_ASCII));
        out = new PrintStream(System.out, false, "US-ASCII");
        // What a driver prints must not get into the answers.
        System.setOut(System.err);
        String url = read();
        String user = read();
        String password = read();
        Connection connection;
        try {
            // The driver of the office suites' databases is too old to announce itself.
            if (url.startsWith("jdbc:hsqldb:")) {
                Class.forName("org.hsqldb.jdbcDriver");
            }
            Properties p = new Properties();
            if (!user.isEmpty()) {
                p.setProperty("user", user);
                p.setProperty("password", password);
            }
            connection = DriverManager.getConnection(url, p);
        } catch (Exception | LinkageError e) {
            fail(e);
            return;
        }
        out.print("+\n");
        out.flush();
        for (String sql = read(); sql != null; sql = read()) {
            try (Statement s = connection.createStatement()) {
                if (s.execute(sql)) {
                    try (ResultSet r = s.getResultSet()) {
                        table(r);
                    }
                } else {
                    out.print("+\n\n\n");
                }
            } catch (Exception e) {
                fail(e);
            }
            out.flush();
        }
    }

    private static void table(ResultSet r) throws Exception {
        // Collected first: a failure half way is an error, not half a table.
        StringBuilder b = new StringBuilder("+\n");
        ResultSetMetaData m = r.getMetaData();
        int n = m.getColumnCount();
        for (int k = 1; k <= n; k++) {
            b.append(k > 1 ? " " : "").append(encode(m.getColumnLabel(k)));
        }
        b.append('\n');
        while (r.next()) {
            for (int k = 1; k <= n; k++) {
                b.append(k > 1 ? " " : "").append(encode(r.getString(k)));
            }
            b.append('\n');
        }
        out.print(b.append('\n'));
    }

    private static void fail(Throwable e) {
        String text = e.getMessage() == null ? e.toString() : e.getMessage();
        out.print("- " + encode(text) + "\n");
        out.flush();
    }

    // "=" is an empty text and "~" none at all: neither is Base64.
    private static String encode(String s) {
        if (s == null) {
            return "~";
        }
        return s.isEmpty()
                ? "="
                : Base64.getEncoder().encodeToString(s.getBytes(StandardCharsets.UTF_8));
    }

    private static String read() throws Exception {
        String line = in.readLine();
        return line == null
                ? null
                : new String(Base64.getDecoder().decode(line), StandardCharsets.UTF_8);
    }
}
