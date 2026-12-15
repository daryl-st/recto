/* The part of MuPDF that the PDF adapter needs, with errors as return values.
 *
 * MuPDF reports errors with longjmp, which must not cross Rust code. So every
 * call that can fail is made here. Functions return 0, or a negative number.
 * Each document has a context of its own and is used by one thread at a time,
 * so no locks are needed. */

#include <mupdf/fitz.h>
#include <mupdf/pdf.h>

enum { OK = 0, DAMAGED = -1, PASSWORD = -2, STOPPED = -3 };

/* The caller hands over memory for a cookie, and stops the drawing by writing
 * to its first field from another thread. */
_Static_assert(offsetof(fz_cookie, abort) == 0 && sizeof(fz_cookie) <= 64, "the caller's cookie has another layout");

/* MuPDF keeps decoded images and fonts up to this size. */
#define CACHE (12 << 20)
#define PAGES 3
#define BUFFER 32768

typedef int (*read_at)(void *user, int64_t offset, unsigned char *out, int length);
typedef void (*on_outline)(void *user, const char *title, int depth, int page);
typedef void (*on_link)(void *user, const float *area, const char *uri, int page);
/* `c` is a character, or 0 after a line and -1 after a block. Nothing comes
 * between the halves of a word that was split at the end of a line. */
typedef void (*on_char)(void *user, int c, const float *box);

typedef struct {
	void *user;
	read_at read;
	int64_t length;
	unsigned char buffer[BUFFER];
} source;

typedef struct {
	int number;
	unsigned used;
	fz_page *page;
	fz_display_list *list;
	fz_rect bounds;
} open_page;

typedef struct {
	fz_context *ctx;
	fz_document *doc;
	open_page pages[PAGES];
	unsigned clock;
} recto_pdf;

static int source_next(fz_context *ctx, fz_stream *stream, size_t max)
{
	source *s = stream->state;
	(void)max;
	int n = s->read(s->user, stream->pos, s->buffer, BUFFER);
	if (n < 0)
		fz_throw(ctx, FZ_ERROR_SYSTEM, "cannot read");
	if (n == 0)
		return EOF;
	stream->rp = s->buffer;
	stream->wp = s->buffer + n;
	stream->pos += n;
	return *stream->rp++;
}

static void source_seek(fz_context *ctx, fz_stream *stream, int64_t offset, int whence)
{
	source *s = stream->state;
	(void)ctx;
	if (whence == SEEK_END)
		offset += s->length;
	else if (whence == SEEK_CUR)
		offset += stream->pos - (stream->wp - stream->rp);
	if (offset < 0)
		offset = 0;
	if (offset > s->length)
		offset = s->length;
	stream->pos = offset;
	stream->rp = stream->wp = s->buffer;
}

static void source_drop(fz_context *ctx, void *state)
{
	fz_free(ctx, state);
}

/* Books that do not contain their Chinese, Japanese or Korean fonts need the
 * one that comes with Android. */
static fz_font *load_cjk_font(fz_context *ctx, const char *name, int ordering, int serif)
{
	static const int index[] = { 3 /* Taiwan */, 2 /* China */, 0 /* Japan */, 1 /* Korea */ };
	static const char *files[] = {
		"/system/fonts/NotoSansCJK-Regular.ttc",
		"/system/fonts/NotoSerifCJK-Regular.ttc",
	};
	fz_font *font = NULL;
	int i = 0;
	fz_var(font);
	fz_var(i);
	if (ordering < 0 || ordering > 3)
		return NULL;
	for (; i < 2 && !font; i++) {
		fz_try(ctx)
			font = fz_new_font_from_file(ctx, name, files[serif ? 1 - i : i], index[ordering], 0);
		fz_catch(ctx)
			fz_ignore_error(ctx);
	}
	return font;
}

void recto_pdf_close(recto_pdf *pdf)
{
	if (!pdf)
		return;
	fz_context *ctx = pdf->ctx;
	for (int i = 0; i < PAGES; i++) {
		fz_drop_display_list(ctx, pdf->pages[i].list);
		fz_drop_page(ctx, pdf->pages[i].page);
	}
	fz_drop_document(ctx, pdf->doc);
	fz_free(ctx, pdf);
	fz_drop_context(ctx);
}

int recto_pdf_open(void *user, read_at read, int64_t length, const char *password, recto_pdf **out)
{
	fz_context *ctx = fz_new_context(NULL, NULL, CACHE);
	recto_pdf *pdf = NULL;
	fz_stream *stream = NULL;
	source *s = NULL;
	int result = OK;
	if (!ctx)
		return DAMAGED;
	fz_set_warning_callback(ctx, NULL, NULL);
	fz_set_error_callback(ctx, NULL, NULL);
	fz_install_load_system_font_funcs(ctx, NULL, load_cjk_font, NULL);
	fz_var(pdf);
	fz_var(stream);
	fz_var(s);
	fz_try(ctx) {
		pdf = fz_malloc_struct(ctx, recto_pdf);
		pdf->ctx = ctx;
		s = fz_malloc_struct(ctx, source);
		s->user = user;
		s->read = read;
		s->length = length;
		stream = fz_new_stream(ctx, s, source_next, source_drop);
		s = NULL;
		stream->seek = source_seek;
		pdf->doc = (fz_document *)pdf_open_document_with_stream(ctx, stream);
		if (fz_needs_password(ctx, pdf->doc) && !(password && fz_authenticate_password(ctx, pdf->doc, password)))
			result = PASSWORD;
		else if (fz_count_pages(ctx, pdf->doc) < 1)
			result = DAMAGED;
	}
	fz_always(ctx) {
		fz_drop_stream(ctx, stream);
		fz_free(ctx, s);
	}
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	if (result == OK) {
		*out = pdf;
	} else if (pdf) {
		recto_pdf_close(pdf);
	} else {
		fz_drop_context(ctx);
	}
	return result;
}

int recto_pdf_count(recto_pdf *pdf)
{
	int count = DAMAGED;
	fz_var(count);
	fz_try(pdf->ctx)
		count = fz_count_pages(pdf->ctx, pdf->doc);
	fz_catch(pdf->ctx)
		fz_ignore_error(pdf->ctx);
	return count;
}

/* Writes at most `size` bytes and returns the length, or -1 if there is none. */
int recto_pdf_metadata(recto_pdf *pdf, const char *key, char *out, int size)
{
	int length = -1;
	fz_var(length);
	fz_try(pdf->ctx)
		length = fz_lookup_metadata(pdf->ctx, pdf->doc, key, out, size);
	fz_catch(pdf->ctx)
		fz_ignore_error(pdf->ctx);
	return length;
}

/* Keeps the last few pages, as they are drawn again at every zoom. */
static open_page *load(recto_pdf *pdf, int number)
{
	fz_context *ctx = pdf->ctx;
	open_page *slot = &pdf->pages[0];
	for (int i = 0; i < PAGES; i++) {
		open_page *p = &pdf->pages[i];
		if (p->page && p->number == number) {
			p->used = ++pdf->clock;
			return p;
		}
		if (p->used < slot->used)
			slot = p;
	}
	fz_drop_display_list(ctx, slot->list);
	fz_drop_page(ctx, slot->page);
	slot->list = NULL;
	slot->page = NULL;
	slot->page = fz_load_page(ctx, pdf->doc, number);
	slot->bounds = fz_bound_page(ctx, slot->page);
	slot->number = number;
	slot->used = ++pdf->clock;
	return slot;
}

int recto_pdf_size(recto_pdf *pdf, int number, float *out)
{
	fz_context *ctx = pdf->ctx;
	int result = OK;
	fz_try(ctx) {
		fz_rect r = load(pdf, number)->bounds;
		out[0] = r.x1 - r.x0;
		out[1] = r.y1 - r.y0;
	}
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	return result;
}

int recto_pdf_render(recto_pdf *pdf, int number, float scale, int left, int top, int width, int height, unsigned char *out, fz_cookie *cookie)
{
	fz_context *ctx = pdf->ctx;
	fz_pixmap *pixmap = NULL;
	fz_device *device = NULL;
	fz_display_list *list = NULL;
	int result = OK;
	fz_var(pixmap);
	fz_var(device);
	fz_var(list);
	fz_try(ctx) {
		open_page *p = load(pdf, number);
		if (!p->list) {
			list = fz_new_display_list(ctx, p->bounds);
			device = fz_new_list_device(ctx, list);
			fz_run_page(ctx, p->page, device, fz_identity, cookie);
			fz_close_device(ctx, device);
			fz_drop_device(ctx, device);
			device = NULL;
			if (cookie->abort)
				fz_throw(ctx, FZ_ERROR_ABORT, "stopped");
			p->list = list;
			list = NULL;
		}
		fz_matrix m = fz_translate(-p->bounds.x0, -p->bounds.y0);
		m = fz_concat(m, fz_scale(scale, scale));
		m = fz_concat(m, fz_translate(-left, -top));
		pixmap = fz_new_pixmap_with_data(ctx, fz_device_rgb(ctx), width, height, NULL, 1, width * 4, out);
		fz_clear_pixmap_with_value(ctx, pixmap, 255);
		device = fz_new_draw_device(ctx, fz_identity, pixmap);
		fz_run_display_list(ctx, p->list, device, m, fz_make_rect(0, 0, width, height), cookie);
		fz_close_device(ctx, device);
	}
	fz_always(ctx) {
		fz_drop_device(ctx, device);
		fz_drop_pixmap(ctx, pixmap);
		fz_drop_display_list(ctx, list);
	}
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	return cookie->abort ? STOPPED : result;
}

static void walk_outline(recto_pdf *pdf, fz_outline *item, int depth, int *left, void *user, on_outline emit)
{
	for (; item && *left > 0; item = item->next) {
		--*left;
		emit(user, item->title ? item->title : "", depth, fz_page_number_from_location(pdf->ctx, pdf->doc, item->page));
		if (depth < 32)
			walk_outline(pdf, item->down, depth + 1, left, user, emit);
	}
}

int recto_pdf_outline(recto_pdf *pdf, void *user, on_outline emit)
{
	fz_context *ctx = pdf->ctx;
	fz_outline *outline = NULL;
	int left = 20000;
	int result = OK;
	fz_var(outline);
	fz_try(ctx) {
		outline = fz_load_outline(ctx, pdf->doc);
		walk_outline(pdf, outline, 0, &left, user, emit);
	}
	fz_always(ctx)
		fz_drop_outline(ctx, outline);
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	return result;
}

static void put(float *out, fz_rect r, fz_rect bounds)
{
	out[0] = r.x0 - bounds.x0;
	out[1] = r.y0 - bounds.y0;
	out[2] = r.x1 - bounds.x0;
	out[3] = r.y1 - bounds.y0;
}

int recto_pdf_links(recto_pdf *pdf, int number, void *user, on_link emit)
{
	fz_context *ctx = pdf->ctx;
	fz_link *links = NULL;
	int result = OK;
	fz_var(links);
	fz_try(ctx) {
		open_page *p = load(pdf, number);
		links = fz_load_links(ctx, p->page);
		for (fz_link *link = links; link; link = link->next) {
			float area[4];
			int page = -1;
			if (!link->uri)
				continue;
			if (!fz_is_external_link(ctx, link->uri))
				page = fz_page_number_from_location(ctx, pdf->doc, fz_resolve_link(ctx, pdf->doc, link->uri, NULL, NULL));
			put(area, link->rect, p->bounds);
			emit(user, area, link->uri, page);
		}
	}
	fz_always(ctx)
		fz_drop_link(ctx, links);
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	return result;
}

int recto_pdf_text(recto_pdf *pdf, int number, void *user, on_char emit)
{
	fz_context *ctx = pdf->ctx;
	fz_stext_page *text = NULL;
	int result = OK;
	fz_var(text);
	fz_try(ctx) {
		open_page *p = load(pdf, number);
		fz_stext_options options = { 0 };
		options.flags = FZ_STEXT_DEHYPHENATE | FZ_STEXT_CLIP;
		text = fz_new_stext_page_from_page(ctx, p->page, &options);
		for (fz_stext_block *block = text->first_block; block; block = block->next) {
			if (block->type != FZ_STEXT_BLOCK_TEXT)
				continue;
			for (fz_stext_line *line = block->u.t.first_line; line; line = line->next) {
				int is_split = line->flags & FZ_STEXT_LINE_FLAGS_JOINED;
				for (fz_stext_char *c = line->first_char; c; c = c->next) {
					float box[4];
					/* The hyphen of a word that goes on in the next line. */
					if (is_split && !c->next && fz_is_unicode_hyphen(c->c))
						break;
					put(box, fz_rect_from_quad(c->quad), p->bounds);
					if (c->c > 0)
						emit(user, c->c, box);
				}
				if (!is_split)
					emit(user, 0, NULL);
			}
			emit(user, -1, NULL);
		}
	}
	fz_always(ctx)
		fz_drop_stext_page(ctx, text);
	fz_catch(ctx) {
		fz_ignore_error(ctx);
		result = DAMAGED;
	}
	return result;
}
