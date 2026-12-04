// libghostty-vt 1.0.x adapter (stable C ABI).
#define ENGINE_NAME "libghostty-vt-1.0.2"
#include <ghostty/vt.h>
#include "common.h"

struct Eng {
  GhosttyTerminal t;
  GhosttyRenderState rs;
  GhosttyRenderStateRowIterator it;
  GhosttyRenderStateRowCells cells;
  int rows;
};

static Eng *eng_new(int cols, int rows) {
  Eng *e = calloc(1, sizeof *e);
  e->rows = rows;
  ghostty_terminal_new(NULL, &e->t, cols, rows);
  ghostty_render_state_new(NULL, &e->rs);
  ghostty_render_state_row_iterator_new(NULL, &e->it);
  ghostty_render_state_row_cells_new(NULL, &e->cells);
  return e;
}
static void eng_free(Eng *e) {
  ghostty_render_state_row_cells_free(e->cells);
  ghostty_render_state_row_iterator_free(e->it);
  ghostty_render_state_free(e->rs);
  ghostty_terminal_free(e->t);
  free(e);
}
static void eng_feed(Eng *e, const uint8_t *b, size_t n) { ghostty_terminal_vt_write(e->t, b, n); }

static void eng_shot(Eng *e, Shot *s) {
  ghostty_render_state_update(e->rs, e->t);
  ghostty_render_state_get(e->rs, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR, &e->it);
  s->rows = calloc(e->rows, sizeof(char *));
  s->nrows = 0;
  while (ghostty_render_state_row_iterator_next(e->it) && s->nrows < e->rows) {
    ghostty_render_state_row_get(e->it, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS, &e->cells);
    char *buf = malloc(4096), *p = buf;
    while (ghostty_render_state_row_cells_next(e->cells)) {
      GhosttyCell raw;
      ghostty_render_state_row_cells_get(e->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW, &raw);
      GhosttyCellWide w = GHOSTTY_CELL_WIDE_NARROW;
      ghostty_cell_get(raw, GHOSTTY_CELL_DATA_WIDE, &w);
      if (w == GHOSTTY_CELL_WIDE_SPACER_TAIL || w == GHOSTTY_CELL_WIDE_SPACER_HEAD) continue;
      uint32_t len = 0;
      ghostty_render_state_row_cells_get(e->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN, &len);
      if (!len) { *p++ = ' '; continue; }
      uint32_t cps[16];
      GhosttyCodepointBuffer g = {.ptr = cps, .cap = 16};
      ghostty_render_state_row_cells_get(e->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF, &g);
      for (size_t i = 0; i < g.len && i < 16; i++) put_utf8(&p, cps[i]);
    }
    *p = 0;
    rtrim(buf);
    s->rows[s->nrows++] = buf;
  }
  uint16_t x = 0, y = 0;
  GhosttyTerminalScreen scr = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
  ghostty_terminal_get(e->t, GHOSTTY_TERMINAL_DATA_CURSOR_X, &x);
  ghostty_terminal_get(e->t, GHOSTTY_TERMINAL_DATA_CURSOR_Y, &y);
  ghostty_terminal_get(e->t, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &scr);
  s->cx = x;
  s->cy = y;
  s->alt = scr == GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
}

typedef struct { uint8_t *p; size_t n, cap; } Buf;
static bool buf_write(void *u, const uint8_t *d, size_t n) {
  Buf *b = u;
  if (b->n + n > b->cap) { b->cap = (b->n + n) * 2; b->p = realloc(b->p, b->cap); }
  memcpy(b->p + b->n, d, n);
  b->n += n;
  return true;
}
static size_t eng_serialize(Eng *e, uint8_t **out) {
  GhosttyFormatter f;
  if (ghostty_formatter_terminal_new(NULL, &f, e->t) != GHOSTTY_SUCCESS) return 0;
  GhosttyFormatterFormat vt = GHOSTTY_FORMATTER_FORMAT_VT;
  GhosttyFormatterExtras ex = GHOSTTY_FORMATTER_EXTRAS_ALL;
  bool trim = false;
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_EMIT, &vt);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_EXTRAS, &ex);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_TRIM, &trim);
  Buf b = {0};
  GhosttyWriter w = {.write = buf_write, .userdata = &b};
  ghostty_formatter_format(f, w);
  ghostty_formatter_free(f);
  *out = b.p;
  return b.n;
}
static size_t eng_native_snapshot_len(Eng *e) {
  size_t need = 0;
  ghostty_snapshot_encode_buf(e->t, NULL, 0, &need);
  return need;
}
