package app.voisify;

/** Something went wrong, in words for the user. */
final class Oops extends Exception {
    final int status; final String reason;
    Oops(int status, String reason, String text) { super(text); this.status = status; this.reason = reason; }
    boolean signedOut() { return reason.equals("invalid_grant"); }
    boolean notAllowed() { return reason.equals("SCOPE"); }
    boolean passing() { return status == 429 || status >= 500 || reason.equals("offline"); } // what is remembered will do meanwhile
}
