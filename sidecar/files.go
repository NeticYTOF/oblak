package main

// Files, both ways. The session's cookie goes to Slack's own hosts and nowhere
// else, a file is never written over another, and a picture reaches the UI as
// a few colours and not as a file for it to read.

import (
	"context"
	"encoding/base64"
	"errors"
	"fmt"
	"image"
	_ "image/gif"
	_ "image/jpeg"
	_ "image/png"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"unicode"
)

const (
	maxUpload     = 1 << 30
	maxThumbBytes = 6 << 20
	maxThumbSide  = 4096
)

// trusted reports whether a link is one the session may be shown to.
func (w *workspace) trusted(link string) bool {
	u, err := url.Parse(link)
	if err != nil {
		return false
	}
	host := strings.ToLower(u.Hostname())
	if u.Scheme == "https" && (host == "slack.com" || strings.HasSuffix(host, ".slack.com")) {
		return true
	}
	home, err := url.Parse(w.api.base)
	return err == nil && u.Scheme == home.Scheme && u.Host == home.Host
}

// fetch opens a file of the workspace's. Its body is the caller's to close.
func (w *workspace) fetch(ctx context.Context, link string) (*http.Response, error) {
	if !w.trusted(link) {
		return nil, &apiError{Code: "not_a_slack_file"}
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, link, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Cookie", w.api.cookie)
	req.Header.Set("Authorization", "Bearer "+w.api.token)
	req.Header.Set("User-Agent", "Mozilla/5.0 oblak/0.1")
	hc := &http.Client{CheckRedirect: func(to *http.Request, via []*http.Request) error {
		if len(via) > 5 {
			return errors.New("too many redirects")
		}
		if !w.trusted(to.URL.String()) {
			to.Header.Del("Cookie")
			to.Header.Del("Authorization")
		}
		return nil
	}}
	resp, err := hc.Do(req)
	if err != nil {
		return nil, err
	}
	if resp.StatusCode != http.StatusOK {
		resp.Body.Close()
		return nil, fmt.Errorf("the file came back as %s", resp.Status)
	}
	return resp, nil
}

func (w *workspace) fileInfo(ctx context.Context, id string) (wireFile, error) {
	var got struct {
		File slackFile `json:"file"`
	}
	err := w.call(ctx, "files.info", form("file", id), &got)
	return got.File.wire(), err
}

// plainName is a file name with nothing in it that a path could be made of.
func plainName(name string) string {
	name = strings.Map(func(r rune) rune {
		if unicode.IsControl(r) || strings.ContainsRune(`<>:"/\|?*`, r) {
			return '_'
		}
		return r
	}, name)
	name = strings.Trim(name, ". ")
	if r := []rune(name); len(r) > 120 {
		ext := []rune(filepath.Ext(name))
		if len(ext) > 12 {
			ext = nil
		}
		name = string(r[:120-len(ext)]) + string(ext)
	}
	stem, _, _ := strings.Cut(strings.ToUpper(name), ".")
	switch stem {
	case "":
		return "file"
	case "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
		"LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9":
		return "_" + name
	}
	return name
}

// place makes a new file for name in dir, numbered when the name is taken.
func place(dir, name string) (*os.File, error) {
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return nil, err
	}
	ext := filepath.Ext(name)
	stem := strings.TrimSuffix(name, ext)
	for n := range 1000 {
		try := name
		if n > 0 {
			try = fmt.Sprintf("%s (%d)%s", stem, n, ext)
		}
		f, err := os.OpenFile(filepath.Join(dir, try), os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0o644)
		if err == nil || !os.IsExist(err) {
			return f, err
		}
	}
	return nil, errors.New("too many files with that name")
}

func (w *workspace) saveFile(ctx context.Context, in args) (interface{}, error) {
	file, err := w.fileInfo(ctx, in.FileID)
	if err != nil {
		return nil, err
	}
	if file.URL == "" {
		return nil, &apiError{Code: "file_has_no_download"}
	}
	dir := in.ToPath
	if dir == "" {
		home, err := os.UserHomeDir()
		if err != nil {
			return nil, err
		}
		dir = filepath.Join(home, "Downloads")
	}
	resp, err := w.fetch(ctx, file.URL)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	// a session Slack does not know gets a sign-in page and a 200
	if strings.HasPrefix(resp.Header.Get("Content-Type"), "text/html") && !strings.Contains(file.Mimetype, "html") {
		return nil, errNotAJSON
	}
	out, err := place(dir, plainName(file.Name))
	if err != nil {
		return nil, err
	}
	_, err = copyAtMost(out, resp.Body, maxUpload)
	if errors.Is(err, errOverLimit) {
		err = errors.New("over a gigabyte, which Slack does not serve")
	}
	if shut := out.Close(); err == nil {
		err = shut
	}
	if err != nil {
		_ = os.Remove(out.Name()) // half of a file is not a file
		return nil, err
	}
	return obj{"path": out.Name()}, nil
}

// errOverLimit says a stream was longer than the caller would take. The caller turns it into
// a sentence about the thing it was reading, because this one knows only the number.
var errOverLimit = errors.New("over the limit")

// copyAtMost copies a stream and stops when it turns out to be over limit. Without it a
// download writes whatever arrives onto the person's disk until it fills: Slack serves no
// file over a gigabyte, so a download bigger than that is not the file that was asked for.
func copyAtMost(dst io.Writer, src io.Reader, limit int64) (int64, error) {
	written, err := io.Copy(dst, io.LimitReader(src, limit+1))
	if err != nil {
		return written, err
	}
	if written > limit {
		return written, errOverLimit
	}
	return written, nil
}

// upload sends files into a channel or a thread, all under one message.
func (w *workspace) upload(ctx context.Context, in args) (interface{}, error) {
	// nothing is asked for until every path is known to be sendable: a refusal that arrives
	// after half the files are in Slack leaves files that are invisible and cannot be
	// deleted from here, so the cheap refusals must cost nothing at all
	for _, path := range in.Paths {
		if _, err := weigh(path); err != nil {
			return nil, fmt.Errorf("%s: %w", filepath.Base(path), err)
		}
	}
	var ids []string
	for _, path := range in.Paths {
		id, err := w.uploadOne(ctx, path)
		if err != nil {
			return w.completeWhatLanded(ctx, in, ids, filepath.Base(path), err)
		}
		ids = append(ids, fmt.Sprintf(`{"id":%q}`, id))
	}
	if len(ids) == 0 {
		return nil, &apiError{Code: "no_files"}
	}
	return done(w.call(ctx, "files.completeUploadExternal", form("files", "["+strings.Join(ids, ",")+"]",
		"channel_id", in.ChannelID, "initial_comment", in.Text, "thread_ts", in.ThreadTS), nil))
}

// completeWhatLanded posts the files whose bytes are already in Slack. A file that was
// uploaded and never completed counts against the workspace's storage and cannot be seen
// or deleted from the client, so a failure partway cannot simply be returned.
func (w *workspace) completeWhatLanded(ctx context.Context, in args, ids []string, failed string, why error) (interface{}, error) {
	if len(ids) == 0 {
		return nil, fmt.Errorf("%s: %w", failed, why)
	}
	_, err := w.call(ctx, "files.completeUploadExternal", form("files", "["+strings.Join(ids, ",")+"]",
		"channel_id", in.ChannelID, "initial_comment", in.Text, "thread_ts", in.ThreadTS), nil)
	if err != nil {
		return nil, fmt.Errorf("%s: %w; the %d already sent could not be posted either: %v", failed, why, len(ids), err)
	}
	return nil, fmt.Errorf("%s: %w; the other %d were posted", failed, why, len(ids))
}

// weigh says whether a path can be sent, before any of it is. The refusals that are about
// the file itself are then free, and a list of five files is not half-sent because the
// fifth is a folder.
func weigh(path string) (int64, error) {
	f, err := os.Open(path)
	if err != nil {
		return 0, err
	}
	defer f.Close()
	about, err := f.Stat()
	if err != nil {
		return 0, err
	}
	switch {
	case !about.Mode().IsRegular():
		return 0, errors.New("not a file")
	case about.Size() == 0:
		return 0, errors.New("the file is empty")
	case about.Size() > maxUpload:
		return 0, errors.New("over a gigabyte")
	}
	return about.Size(), nil
}

func (w *workspace) uploadOne(ctx context.Context, path string) (string, error) {
	size, err := weigh(path)
	if err != nil {
		return "", err
	}
	f, err := os.Open(path)
	if err != nil {
		return "", err
	}
	defer f.Close()
	var got struct {
		URL string `json:"upload_url"`
		ID  string `json:"file_id"`
	}
	err = w.call(ctx, "files.getUploadURLExternal", form("filename", filepath.Base(path),
		"length", strconv.FormatInt(size, 10)), &got)
	if err != nil {
		return "", err
	}
	if !w.trusted(got.URL) {
		return "", &apiError{Code: "not_a_slack_upload"}
	}
	// the link is the permission: nothing of the session goes with the bytes
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, got.URL, f)
	if err != nil {
		return "", err
	}
	req.ContentLength = size
	req.Header.Set("Content-Type", "application/octet-stream")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return "", err
	}
	resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("slack answered the upload with %s", resp.Status)
	}
	return got.ID, nil
}

// thumb is a picture as rows of rgb, no larger than width by height.
func (w *workspace) thumb(ctx context.Context, in args) (interface{}, error) {
	resp, err := w.fetch(ctx, in.URL)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	// a picture over the limit is too large, not broken: without this the read is cut
	// short, the decode fails, and the person is told their picture is not one
	if size, err := strconv.ParseInt(resp.Header.Get("Content-Length"), 10, 64); err == nil && size > maxThumbBytes {
		return nil, tooBig(size)
	}
	limited := &counting{r: io.LimitReader(resp.Body, maxThumbBytes+1)}
	var head strings.Builder
	about, _, err := image.DecodeConfig(io.TeeReader(limited, &head))
	if err != nil {
		if limited.n > maxThumbBytes {
			return nil, tooBig(limited.n)
		}
		return nil, &apiError{Code: "not_a_picture"}
	}
	if about.Width > maxThumbSide || about.Height > maxThumbSide {
		return nil, &apiError{Code: "picture_too_large", Message: fmt.Sprintf(
			"the picture is %d by %d and %d by %d is the most this draws",
			about.Width, about.Height, maxThumbSide, maxThumbSide)}
	}
	src, _, err := image.Decode(io.MultiReader(strings.NewReader(head.String()), limited))
	if err != nil {
		if limited.n > maxThumbBytes {
			return nil, tooBig(limited.n)
		}
		return nil, &apiError{Code: "not_a_picture"}
	}
	wide, tall, rgb := shrink(src, min(max(in.Width, 1), 200), min(max(in.Height, 1), 200), shade(in.Under))
	return obj{"id": in.ID, "width": wide, "height": tall, "rgb": base64.StdEncoding.EncodeToString(rgb)}, nil
}

// tooBig says the picture is over the limit and by how much, because "not a picture"
// sends someone to look for a broken file that is not broken.
func tooBig(size int64) error {
	return &apiError{Code: "picture_too_large", Message: fmt.Sprintf(
		"the picture is %.1f MB and %.1f MB is the most this draws", float64(size)/(1<<20), float64(maxThumbBytes)/(1<<20))}
}

// counting counts what was read through it, so a decode that fails can say whether it
// failed because the picture is not one or because it was cut off at the limit.
type counting struct {
	r io.Reader
	n int64
}

func (c *counting) Read(p []byte) (int, error) {
	n, err := c.r.Read(p)
	c.n += int64(n)
	return n, err
}

// shade reads rrggbb. What it cannot read is white, which is what a picture with
// holes in it was most likely made on.
func shade(hex string) [3]uint64 {
	n, err := strconv.ParseUint(hex, 16, 24)
	if err != nil || len(hex) != 6 {
		n = 0xffffff
	}
	return [3]uint64{n >> 16, n >> 8 & 0xff, n & 0xff}
}

// shrink averages a picture down to fit a box, keeping its shape. Where it can
// be seen through, what is under it shows.
// sampler reads the pixels of a decoded picture without going through the Image interface
// for every one of them. A 4096 by 4096 picture is sixteen million At calls, each handing
// back a colour through an interface, all of it inside the sixty seconds a command is
// allowed; the same picture read through RGBAAt is the same bytes without the boxing.
// Anything not named here falls back to At, so a format nobody thought of is slow rather
// than wrong.
func sampler(src image.Image) func(x, y int) (uint32, uint32, uint32, uint32) {
	switch m := src.(type) {
	case *image.RGBA:
		return func(x, y int) (uint32, uint32, uint32, uint32) { c := m.RGBAAt(x, y); return c.RGBA() }
	case *image.NRGBA:
		return func(x, y int) (uint32, uint32, uint32, uint32) { c := m.NRGBAAt(x, y); return c.RGBA() }
	case *image.YCbCr:
		return func(x, y int) (uint32, uint32, uint32, uint32) { c := m.YCbCrAt(x, y); return c.RGBA() }
	case *image.Gray:
		return func(x, y int) (uint32, uint32, uint32, uint32) { c := m.GrayAt(x, y); return c.RGBA() }
	}
	return func(x, y int) (uint32, uint32, uint32, uint32) { return src.At(x, y).RGBA() }
}

func shrink(src image.Image, boxW, boxH int, under [3]uint64) (int, int, []byte) {
	b := src.Bounds()
	if b.Empty() {
		return 0, 0, nil
	}
	wide, tall := boxW, max(1, boxW*b.Dy()/b.Dx())
	if tall > boxH {
		wide, tall = max(1, boxH*b.Dx()/b.Dy()), boxH
	}
	out := make([]byte, 0, wide*tall*3)
	at := sampler(src)
	for y := range tall {
		for x := range wide {
			x0, x1 := b.Min.X+x*b.Dx()/wide, b.Min.X+(x+1)*b.Dx()/wide
			y0, y1 := b.Min.Y+y*b.Dy()/tall, b.Min.Y+(y+1)*b.Dy()/tall
			var r, g, bl, a, n uint64
			for py := y0; py < max(y1, y0+1); py++ {
				for px := x0; px < max(x1, x0+1); px++ {
					cr, cg, cb, ca := at(px, py)
					r, g, bl, a, n = r+uint64(cr), g+uint64(cg), bl+uint64(cb), a+uint64(ca), n+1
				}
			}
			hole := 0xffff - a/n
			for i, c := range [3]uint64{r, g, bl} {
				out = append(out, byte((c/n+hole*under[i]/255)>>8))
			}
		}
	}
	return wide, tall, out
}
