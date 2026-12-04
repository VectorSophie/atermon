// Shared harness for C engine adapters (same trace format and JSON as rust/src/lib.rs).
// An adapter defines: eng_new, eng_free, eng_feed, eng_shot, eng_serialize (may return 0), ENGINE_NAME.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef struct Eng Eng;
typedef struct {
  char **rows;  // UTF-8, right-trimmed
  int nrows, cy, cx, alt;
} Shot;
static Eng *eng_new(int cols, int rows);
static void eng_free(Eng *e);
static void eng_feed(Eng *e, const uint8_t *b, size_t n);
static void eng_shot(Eng *e, Shot *s);
static size_t eng_serialize(Eng *e, uint8_t **out);  // returns 0 when unsupported
static size_t eng_native_snapshot_len(Eng *e);       // engine-native binary snapshot, 0 if none

static void put_utf8(char **p, uint32_t c) {
  char *o = *p;
  if (c < 0x80) *o++ = c;
  else if (c < 0x800) { *o++ = 0xC0 | c >> 6; *o++ = 0x80 | (c & 63); }
  else if (c < 0x10000) { *o++ = 0xE0 | c >> 12; *o++ = 0x80 | (c >> 6 & 63); *o++ = 0x80 | (c & 63); }
  else { *o++ = 0xF0 | c >> 18; *o++ = 0x80 | (c >> 12 & 63); *o++ = 0x80 | (c >> 6 & 63); *o++ = 0x80 | (c & 63); }
  *p = o;
}
static void rtrim(char *s) {
  size_t n = strlen(s);
  while (n && s[n - 1] == ' ') s[--n] = 0;
}
static void json_str(const char *s) {
  putchar('"');
  for (; *s; s++) {
    unsigned char c = *s;
    if (c == '"' || c == '\\') printf("\\%c", c);
    else if (c < 0x20) printf("\\u%04x", c);
    else putchar(c);
  }
  putchar('"');
}
static void shot_free(Shot *s) {
  for (int i = 0; i < s->nrows; i++) free(s->rows[i]);
  free(s->rows);
}
static int shot_eq(Shot *a, Shot *b) {
  if (a->nrows != b->nrows || a->cy != b->cy || a->cx != b->cx) return 0;
  for (int i = 0; i < a->nrows; i++) if (strcmp(a->rows[i], b->rows[i])) return 0;
  return 1;
}
static double now_ns(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e9 + t.tv_nsec;
}

int main(int argc, char **argv) {
  int cols = atoi(argv[2]), rows = atoi(argv[3]), repeat = argc > 4 ? atoi(argv[4]) : 1;
  FILE *f = fopen(argv[1], "rb");
  fseek(f, 0, SEEK_END);
  long n = ftell(f);
  rewind(f);
  uint8_t *b = malloc(n);
  fread(b, 1, n, f);
  fclose(f);
  if (getenv("FRAMES")) {  // E4/E6: one JSON line per output chunk (= a frame a live observer could see) and per mark
    Eng *e = eng_new(cols, rows);
    for (long i = 0; i + 5 <= n;) {
      uint32_t len;
      memcpy(&len, b + i + 1, 4);
      if (b[i] == 'o') {
        eng_feed(e, b + i + 5, len);
        Shot s;
        eng_shot(e, &s);
        printf("{\"o\":%u,\"rows\":[", len);
        for (int r = 0; r < s.nrows; r++) { if (r) putchar(','); json_str(s.rows[r]); }
        printf("],\"cursor\":[%d,%d]}\n", s.cy, s.cx);
        shot_free(&s);
      } else printf("{\"m\":\"%.*s\"}\n", (int)len, b + i + 5);
      i += 5 + len;
    }
    return 0;
  }
  double t0 = now_ns();
  for (int r = 0; r < repeat; r++) {
    Eng *e = eng_new(cols, rows);
    for (long i = 0; i + 5 <= n;) {
      uint32_t len;
      memcpy(&len, b + i + 1, 4);
      if (b[i] == 'o') eng_feed(e, b + i + 5, len);
      i += 5 + len;
    }
    eng_free(e);
  }
  double feed_ns = (now_ns() - t0) / repeat;
  Eng *e = eng_new(cols, rows);
  printf("{\"engine\":\"%s\",\"feed_ns\":%.0f,\"checkpoints\":[", ENGINE_NAME, feed_ns);
  int first = 1;
  for (long i = 0; i + 5 <= n;) {
    uint32_t len;
    memcpy(&len, b + i + 1, 4);
    if (b[i] == 'o') eng_feed(e, b + i + 5, len);
    else {
      Shot s;
      eng_shot(e, &s);
      printf("%s{\"mark\":\"%.*s\",\"rows\":[", first ? "" : ",", (int)len, b + i + 5);
      first = 0;
      for (int r = 0; r < s.nrows; r++) { if (r) putchar(','); json_str(s.rows[r]); }
      printf("],\"cursor\":[%d,%d],\"alt\":%s", s.cy, s.cx, s.alt ? "true" : "false");
      uint8_t *ser = 0;
      size_t sl = eng_serialize(e, &ser);
      if (sl) {
        Eng *g = eng_new(cols, rows);
        eng_feed(g, ser, sl);
        Shot s2;
        eng_shot(g, &s2);
        printf(",\"ser_len\":%zu,\"rt_ok\":%s", sl, shot_eq(&s, &s2) ? "true" : "false");
        shot_free(&s2);
        eng_free(g);
        free(ser);
      } else printf(",\"ser_len\":null,\"rt_ok\":null");
      size_t nl = eng_native_snapshot_len(e);
      if (nl) printf(",\"native_snapshot_len\":%zu", nl);
      putchar('}');
      shot_free(&s);
    }
    i += 5 + len;
  }
  printf("]}\n");
  return 0;
}
