package app.voisify;

import java.util.ArrayList;
import java.util.List;

/** What a list on the screen shows. */
final class Page {
    Item head;
    List<Item> items = new ArrayList<>();
    int next = -1, total = -1;
    String note, version = "";
    boolean hidden, asked; // hidden: Spotify does not tell other apps what is in it; asked: Spotify was asked just now
    Page() {}
    Page(List<Item> l) { items = l; }

    /** Moves the song at place `f` before the one at `t`, or takes `uri` out. Places are the ones Spotify counts. */
    void move(int f, int t) {
        for (Item i : items) i.at = i.at == f ? (t > f ? t - 1 : t) : f < i.at && i.at < t ? i.at - 1 : t <= i.at && i.at < f ? i.at + 1 : i.at;
        java.util.Collections.sort(items, (a, b) -> Integer.compare(a.at, b.at));
    }
    void remove(String uri) {
        int gone = 0; List<Item> left = new ArrayList<>();
        for (Item i : items) if (i.uri.equals(uri)) gone++; else { i.at -= gone; left.add(i); }
        items = left;
        if (next >= 0) next = Math.max(0, next - gone);
        if (total >= 0) total -= gone;
        if (head != null && head.total >= 0) head.total -= gone;
    }
}
