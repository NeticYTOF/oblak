package main

// Files, both ways, without a Slack account: which links the session's cookie
// may be shown to, what a file name becomes before it is a path, where a second
// file of the same name goes, and the two size limits.

import (
	"bytes"
	"context"
	"encoding/base64"
	"errors"
	"image"
	"image/color"
	"image/png"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"testing"
)

func aWorkspace(base string) *workspace {
	return &workspace{api: newAPI(base, "xoxc-a-token", "d=xoxd-a-cookie")}
}

func TestTheCookieGoesToSlacksOwnHostsAndNowhereElse(t *testing.T) {
	w := aWorkspace("https://acme.slack.com/api")

	for _, link := range []string{
		"https://slack.com/files-pri/T01-F01/x.png",
		"https://files.slack.com/files-pri/T01-F01/x.png",
		"https://acme.slack.com/api/files.info",
	} {
		if !w.trusted(link) {
			t.Errorf("%q was refused", link)
		}
	}
	for _, link := range []string{
		"http://files.slack.com/files-pri/T01-F01/x.png", // not https
		"https://notslack.com/x.png",
		"https://slack.com.evil.example/x.png",
		"https://evil.example/x.png",
		"://not a link",
	} {
		if w.trusted(link) {
			t.Errorf("%q was trusted", link)
		}
	}
}

func TestFetchRefusesALinkThatIsNotSlacksWithoutAsking(t *testing.T) {
	w := aWorkspace("https://acme.slack.com/api")

	_, err := w.fetch(context.Background(), "https://evil.example/x.png")
	if err == nil {
		t.Fatal("a link that is not Slack's was fetched")
	}
	if !said(err, "not_a_slack_file") {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func TestFetchSendsTheCookieAndTheTokenToSlack(t *testing.T) {
	var gotCookie, gotAuth string
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		gotCookie = r.Header.Get("Cookie")
		gotAuth = r.Header.Get("Authorization")
		_, _ = rw.Write([]byte("the bytes"))
	}))
	defer srv.Close()

	resp, err := aWorkspace(srv.URL+"/api").fetch(context.Background(), srv.URL+"/file")
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	defer resp.Body.Close()

	if gotCookie != "d=xoxd-a-cookie" {
		t.Errorf("cookie = %q", gotCookie)
	}
	if gotAuth != "Bearer xoxc-a-token" {
		t.Errorf("authorization = %q", gotAuth)
	}
}

func TestFetchSaysWhatCameBackWhenItIsNotTheFile(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		http.Error(rw, "gone", http.StatusNotFound)
	}))
	defer srv.Close()

	_, err := aWorkspace(srv.URL+"/api").fetch(context.Background(), srv.URL+"/file")
	if err == nil {
		t.Fatal("a 404 came back as a file")
	}
	if !strings.Contains(err.Error(), "404") {
		t.Fatalf("the refusal does not say what came back: %v", err)
	}
}

func TestARedirectToAnotherHostLosesTheCookie(t *testing.T) {
	var elsewhereCookie, elsewhereAuth string
	elsewhere := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		elsewhereCookie = r.Header.Get("Cookie")
		elsewhereAuth = r.Header.Get("Authorization")
		_, _ = rw.Write([]byte("the bytes"))
	}))
	defer elsewhere.Close()

	home := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		http.Redirect(rw, r, elsewhere.URL+"/file", http.StatusFound)
	}))
	defer home.Close()

	resp, err := aWorkspace(home.URL+"/api").fetch(context.Background(), home.URL+"/file")
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	defer resp.Body.Close()

	if elsewhereCookie != "" || elsewhereAuth != "" {
		t.Fatalf("the session went with the redirect: cookie %q, authorization %q", elsewhereCookie, elsewhereAuth)
	}
}

func TestAFileNameBecomesSomethingAPathCanBeMadeOf(t *testing.T) {
	for name, want := range map[string]string{
		"plan.md":               "plan.md",
		"a<b>c:d\"e/f\\g|h?i*j": "a_b_c_d_e_f_g_h_i_j",
		"  ..plan.md..  ":       "plan.md",
		"":                      "file",
		"CON":                   "_CON",
		"con.txt":               "_con.txt",
		"nul":                   "_nul",
	} {
		if got := plainName(name); got != want {
			t.Errorf("plainName(%q) = %q, wanted %q", name, got, want)
		}
	}
}

func TestALongFileNameKeepsItsExtension(t *testing.T) {
	got := plainName(strings.Repeat("a", 200) + ".png")

	if n := len([]rune(got)); n != 120 {
		t.Fatalf("%d runes, wanted 120", n)
	}
	if !strings.HasSuffix(got, ".png") {
		t.Fatalf("the extension was lost: %q", got[len(got)-8:])
	}
}

func TestASecondFileOfTheSameNameIsNumbered(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "Downloads")

	first, err := place(dir, "plan.md")
	if err != nil {
		t.Fatalf("first: %v", err)
	}
	first.Close()
	second, err := place(dir, "plan.md")
	if err != nil {
		t.Fatalf("second: %v", err)
	}
	second.Close()

	if got := filepath.Base(second.Name()); got != "plan (1).md" {
		t.Fatalf("the second file is called %q", got)
	}
	if _, err := os.Stat(filepath.Join(dir, "plan.md")); err != nil {
		t.Fatalf("the first file is not there: %v", err)
	}
}

func TestAResponseOverTheLimitIsRefusedRatherThanRead(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		rw.Header().Set("Content-Type", "application/json")
		_, _ = rw.Write([]byte(`{"ok":true,"padding":"`))
		_, _ = rw.Write([]byte(strings.Repeat("a", maxResponseBytes)))
		_, _ = rw.Write([]byte(`"}`))
	}))
	defer srv.Close()

	err := newAPI(srv.URL+"/api/", "xoxc-a-token", "d=xoxd-a-cookie").
		call(context.Background(), "auth.test", nil, nil)
	if err == nil {
		t.Fatal("a response over the limit was read as an answer")
	}
	if !strings.Contains(err.Error(), "response over") {
		t.Fatalf("the refusal does not name the limit: %v", err)
	}
}

func TestUploadRefusesWhatItCannotSendBeforeAskingSlack(t *testing.T) {
	dir := t.TempDir()
	w := aWorkspace("http://127.0.0.1:1/api") // nothing listens here: a check that got past these would fail loudly

	if _, err := w.uploadOne(context.Background(), dir); err == nil || !strings.Contains(err.Error(), "not a file") {
		t.Fatalf("a directory came back as %v", err)
	}

	empty := filepath.Join(dir, "empty.txt")
	if err := os.WriteFile(empty, nil, 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	if _, err := w.uploadOne(context.Background(), empty); err == nil || !strings.Contains(err.Error(), "empty") {
		t.Fatalf("an empty file came back as %v", err)
	}

	big := filepath.Join(dir, "big.bin")
	f, err := os.Create(big)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if err := f.Truncate(maxUpload + 1); err != nil {
		f.Close()
		t.Skipf("this disk will not make a file of %d bytes: %v", maxUpload+1, err)
	}
	f.Close()
	if _, err := w.uploadOne(context.Background(), big); err == nil || !strings.Contains(err.Error(), "gigabyte") {
		t.Fatalf("a file over the limit came back as %v", err)
	}
}

// aPicture is a png of the given size, encoded here so the test needs no file.
func aPicture(t *testing.T, wide, tall int) []byte {
	t.Helper()
	img := image.NewRGBA(image.Rect(0, 0, wide, tall))
	for x := range wide {
		for y := range tall {
			img.Set(x, y, color.RGBA{R: uint8(x), G: uint8(y), B: 0x40, A: 0xff})
		}
	}
	var buf bytes.Buffer
	if err := png.Encode(&buf, img); err != nil {
		t.Fatalf("encode: %v", err)
	}
	return buf.Bytes()
}

func serving(t *testing.T, body []byte) *httptest.Server {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		_, _ = rw.Write(body)
	}))
	t.Cleanup(srv.Close)
	return srv
}

func TestAPictureComesBackAsRowsOfColour(t *testing.T) {
	srv := serving(t, aPicture(t, 4, 2))
	w := aWorkspace(srv.URL + "/api")

	got, err := w.thumb(context.Background(), args{URL: srv.URL + "/picture.png", ID: "F01", Width: 4, Height: 2})
	if err != nil {
		t.Fatalf("thumb: %v", err)
	}
	pic, ok := got.(obj)
	if !ok {
		t.Fatalf("thumb answered with %T", got)
	}
	if pic["width"] != 4 || pic["height"] != 2 {
		t.Fatalf("size = %v by %v", pic["width"], pic["height"])
	}
	rgb, err := base64.StdEncoding.DecodeString(pic["rgb"].(string))
	if err != nil {
		t.Fatalf("rgb is not base64: %v", err)
	}
	if len(rgb) != 4*2*3 {
		t.Fatalf("%d bytes of colour for 4 by 2, wanted %d", len(rgb), 4*2*3)
	}
}

func TestSomethingThatIsNotAPictureSaysSo(t *testing.T) {
	srv := serving(t, []byte("this is not a png"))
	w := aWorkspace(srv.URL + "/api")

	_, err := w.thumb(context.Background(), args{URL: srv.URL + "/notes.txt", ID: "F02", Width: 10, Height: 10})
	if err == nil {
		t.Fatal("a text file was drawn as a picture")
	}
	if !said(err, "not_a_picture") {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func TestAPictureWiderThanTheLimitSaysSo(t *testing.T) {
	srv := serving(t, aPicture(t, maxThumbSide+1, 1))
	w := aWorkspace(srv.URL + "/api")

	_, err := w.thumb(context.Background(), args{URL: srv.URL + "/wide.png", ID: "F03", Width: 10, Height: 10})
	if err == nil {
		t.Fatal("a picture over the side limit was drawn")
	}
	if !said(err, "picture_too_large") {
		t.Fatalf("the refusal came back as %v", err)
	}
}

func TestShadeReadsHexAndFallsBackToWhite(t *testing.T) {
	for hex, want := range map[string][3]uint64{
		"ff0000": {255, 0, 0},
		"00ff00": {0, 255, 0},
		"0000ff": {0, 0, 255},
		"zzzzzz": {255, 255, 255},
		"fff":    {255, 255, 255},
		"":       {255, 255, 255},
	} {
		if got := shade(hex); got != want {
			t.Errorf("shade(%q) = %v, wanted %v", hex, got, want)
		}
	}
}

func aFlatPicture(wide, tall int, c color.Color) image.Image {
	img := image.NewRGBA(image.Rect(0, 0, wide, tall))
	for x := range wide {
		for y := range tall {
			img.Set(x, y, c)
		}
	}
	return img
}

func TestAPictureShrinksToTheBoxItIsGiven(t *testing.T) {
	wide, tall, rgb := shrink(aFlatPicture(4, 4, color.RGBA{R: 0xff, A: 0xff}), 2, 2, [3]uint64{})

	if wide != 2 || tall != 2 {
		t.Fatalf("shrank to %d by %d, wanted 2 by 2", wide, tall)
	}
	if len(rgb) != 2*2*3 {
		t.Fatalf("%d bytes of colour, wanted %d", len(rgb), 2*2*3)
	}
	for i := 0; i < len(rgb); i += 3 {
		if rgb[i] != 0xff || rgb[i+1] != 0 || rgb[i+2] != 0 {
			t.Fatalf("pixel %d is %v", i/3, rgb[i:i+3])
		}
	}
}

func TestAWidePictureKeepsItsShape(t *testing.T) {
	wide, tall, _ := shrink(aFlatPicture(8, 4, color.RGBA{A: 0xff}), 4, 4, [3]uint64{})

	if wide != 4 || tall != 2 {
		t.Fatalf("8 by 4 shrank to %d by %d, wanted 4 by 2", wide, tall)
	}
}

func TestATallPictureKeepsItsShape(t *testing.T) {
	wide, tall, _ := shrink(aFlatPicture(2, 8, color.RGBA{A: 0xff}), 4, 4, [3]uint64{})

	if wide != 1 || tall != 4 {
		t.Fatalf("2 by 8 shrank to %d by %d, wanted 1 by 4", wide, tall)
	}
}

func TestAHoleIsFilledWithWhatIsUnderIt(t *testing.T) {
	_, _, rgb := shrink(aFlatPicture(2, 2, color.RGBA{}), 2, 2, [3]uint64{0xff, 0xff, 0xff})

	for i := 0; i < len(rgb); i += 3 {
		if rgb[i] != 0xff || rgb[i+1] != 0xff || rgb[i+2] != 0xff {
			t.Fatalf("a hole came out as %v", rgb[i:i+3])
		}
	}
}

func TestAnEmptyPictureIsNothing(t *testing.T) {
	wide, tall, rgb := shrink(image.NewRGBA(image.Rect(0, 0, 0, 0)), 4, 4, [3]uint64{})

	if wide != 0 || tall != 0 || rgb != nil {
		t.Fatalf("an empty picture gave %d by %d and %d bytes", wide, tall, len(rgb))
	}
}

func TestAThousandFilesOfTheSameNameIsWhereItStops(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "Downloads")

	for n := range 1000 {
		f, err := place(dir, "plan.md")
		if err != nil {
			t.Fatalf("file %d: %v", n, err)
		}
		f.Close()
	}

	if _, err := place(dir, "plan.md"); err == nil {
		t.Fatal("a thousand and first file of the same name was made anyway")
	} else if !strings.Contains(err.Error(), "too many files") {
		t.Fatalf("the refusal came back as %v", err)
	}

	// and a different name is still fine
	other, err := place(dir, "other.md")
	if err != nil {
		t.Fatalf("a different name was refused too: %v", err)
	}
	other.Close()
}

// A picture over the size limit must say it is too large and by how much: telling
// someone their PNG is not an image sends them looking for a broken file that is not broken.
func TestAPictureOverTheSizeLimitSaysHowBigItIs(t *testing.T) {
	big := append(aPicture(t, 40, 20), bytes.Repeat([]byte{0}, int(maxThumbBytes)+(2<<20))...)
	for _, how := range []struct {
		name   string
		length bool
	}{
		{"when the server says how big it is", true},
		{"when it does not", false},
	} {
		t.Run(how.name, func(t *testing.T) {
			srv := httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
				rw.Header().Set("Content-Type", "image/png")
				if how.length {
					rw.Header().Set("Content-Length", strconv.Itoa(len(big)))
				} else {
					rw.WriteHeader(http.StatusOK)
					rw.(http.Flusher).Flush() // no length known, so the body arrives in pieces
				}
				_, _ = rw.Write(big)
			}))
			t.Cleanup(srv.Close)
			w := aWorkspace(srv.URL + "/api")

			_, err := w.thumb(context.Background(), args{URL: srv.URL + "/big.png", ID: "F05", Width: 10, Height: 10})
			if err == nil {
				t.Fatal("a picture over the size limit was drawn")
			}
			if !said(err, "picture_too_large") {
				t.Fatalf("the refusal came back as %v", err)
			}
			if !strings.Contains(err.Error(), "MB") {
				t.Fatalf("the refusal does not say how big it is: %v", err)
			}
			if how.length && !strings.Contains(err.Error(), "8.0 MB") {
				t.Fatalf("the refusal does not say the size it was: %v", err)
			}
		})
	}
}

// A file that cannot be sent must be noticed before anything is: five files and a folder
// must not leave four of them in Slack, invisible, because the fifth was a folder.
func TestAFileThatCannotBeSentStopsTheUploadBeforeAnyIs(t *testing.T) {
	dir := t.TempDir()
	good := filepath.Join(dir, "good.txt")
	if err := os.WriteFile(good, []byte("hello"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	srv, seen := aSlackThatAnswers(t, map[string]string{
		"files.getUploadURLExternal": `{"ok":true,"upload_url":"` + "http://127.0.0.1:1/up" + `","file_id":"F01"}`,
	})
	w := aWorkspace(srv.URL + "/api")

	_, err := w.upload(context.Background(), args{Paths: []string{good, dir}, ChannelID: "C1"})
	if err == nil || !strings.Contains(err.Error(), "not a file") {
		t.Fatalf("a folder in the list came back as %v", err)
	}
	for _, call := range seen() {
		if call.method == "files.getUploadURLExternal" {
			t.Fatal("Slack was asked for an upload link before the folder was noticed")
		}
	}
}

// A failure partway through the bytes cannot just be returned: a file whose bytes are in
// Slack and never completed is invisible and cannot be deleted from the client, so what did
// land is posted, and the error says which file failed and how many made it.
func TestAFailurePartwayStillPostsWhatLanded(t *testing.T) {
	dir := t.TempDir()
	one := filepath.Join(dir, "one.txt")
	two := filepath.Join(dir, "two.txt")
	for _, f := range []string{one, two} {
		if err := os.WriteFile(f, []byte("x"), 0o600); err != nil {
			t.Fatalf("write: %v", err)
		}
	}

	var mu sync.Mutex
	var calls []posted
	var srv *httptest.Server
	srv = httptest.NewServer(http.HandlerFunc(func(rw http.ResponseWriter, r *http.Request) {
		if strings.HasPrefix(r.URL.Path, "/upload/") {
			if strings.HasSuffix(r.URL.Path, "two.txt") {
				rw.WriteHeader(http.StatusInternalServerError)
				return
			}
			_, _ = rw.Write([]byte("took it"))
			return
		}
		_ = r.ParseForm()
		method := strings.TrimPrefix(r.URL.Path, "/api/")
		mu.Lock()
		calls = append(calls, posted{method: method, form: r.PostForm})
		mu.Unlock()
		rw.Header().Set("Content-Type", "application/json")
		switch method {
		case "files.getUploadURLExternal":
			name := r.PostForm.Get("filename")
			_, _ = rw.Write([]byte(`{"ok":true,"upload_url":"` + srv.URL + `/upload/` + name + `","file_id":"F-` + name + `"}`))
		case "files.completeUploadExternal":
			_, _ = rw.Write([]byte(`{"ok":true,"files":[]}`))
		default:
			_, _ = rw.Write([]byte(`{"ok":true}`))
		}
	}))
	t.Cleanup(srv.Close)
	w := aWorkspace(srv.URL + "/api")

	_, err := w.upload(context.Background(), args{Paths: []string{one, two}, ChannelID: "C1", Text: "here they are"})
	if err == nil {
		t.Fatal("an upload whose second file was refused came back with no error")
	}
	if !strings.Contains(err.Error(), "two.txt") || !strings.Contains(err.Error(), "the other 1 were posted") {
		t.Fatalf("the error does not say which failed and what landed: %v", err)
	}

	mu.Lock()
	defer mu.Unlock()
	var completed []posted
	for _, call := range calls {
		if call.method == "files.completeUploadExternal" {
			completed = append(completed, call)
		}
	}
	if len(completed) != 1 {
		t.Fatalf("files.completeUploadExternal was called %d times, wanted once for the file that landed", len(completed))
	}
	if got := completed[0].form.Get("files"); !strings.Contains(got, "F-one.txt") || strings.Contains(got, "two") {
		t.Errorf("what was completed is %q, wanted only the file that landed", got)
	}
	if got := completed[0].form.Get("initial_comment"); got != "here they are" {
		t.Errorf("the comment posted with the landed file is %q", got)
	}
}

// hiddenPicture is an Image and nothing more, so shrink cannot take a shortcut through it.
type hiddenPicture struct{ image.Image }

// The shortcut through RGBAAt must be the same picture, not a faster different one: the
// same source read both ways has to come out byte for byte identical, alpha included.
func TestAShrunkPictureIsTheSameWhicheverWayItIsRead(t *testing.T) {
	img := image.NewNRGBA(image.Rect(0, 0, 64, 48))
	for x := range 64 {
		for y := range 48 {
			img.Set(x, y, color.NRGBA{R: uint8(x * 4), G: uint8(y * 5), B: uint8(x + y), A: uint8(x * 4)})
		}
	}
	under := [3]uint64{0x20, 0x20, 0x20}

	wide, tall, fast := shrink(img, 8, 8, under)
	wantWide, wantTall, slow := shrink(hiddenPicture{img}, 8, 8, under)
	if wide != wantWide || tall != wantTall {
		t.Fatalf("the shortcut drew %d by %d, the interface drew %d by %d", wide, tall, wantWide, wantTall)
	}
	if !bytes.Equal(fast, slow) {
		differ := 0
		for i := range fast {
			if i >= len(slow) || fast[i] != slow[i] {
				differ++
			}
		}
		t.Fatalf("the shortcut changed the picture: %d of %d bytes differ", differ, len(fast))
	}
}

// The number the change is judged on: allocations per shrink of a 2048 by 2048 picture,
// read the fast way and through the interface. Run at 04:00 with -benchmem -count=3.
func BenchmarkShrinkOfABigPicture(b *testing.B) {
	img := image.NewNRGBA(image.Rect(0, 0, 2048, 2048))
	for i := range img.Pix {
		img.Pix[i] = uint8(i)
	}
	under := [3]uint64{0x10, 0x10, 0x10}
	b.ReportAllocs()
	for i := 0; i < b.N; i++ {
		shrink(img, 200, 200, under)
	}
}

func BenchmarkShrinkOfABigPictureThroughTheInterface(b *testing.B) {
	img := image.NewNRGBA(image.Rect(0, 0, 2048, 2048))
	for i := range img.Pix {
		img.Pix[i] = uint8(i)
	}
	hidden := hiddenPicture{img}
	under := [3]uint64{0x10, 0x10, 0x10}
	b.ReportAllocs()
	for i := 0; i < b.N; i++ {
		shrink(hidden, 200, 200, under)
	}
}

// A download has no other limit, so the one thing that stops it filling the disk is this.
func TestADownloadOverTheLimitIsStoppedAndSaysSo(t *testing.T) {
	var buf bytes.Buffer
	written, err := copyAtMost(&buf, strings.NewReader("12345"), 4)
	if !errors.Is(err, errOverLimit) {
		t.Fatalf("five bytes into a limit of four came back as %v", err)
	}
	if written != 5 {
		t.Errorf("it read %d bytes, wanted the limit plus one and no more", written)
	}
	if buf.Len() != 5 {
		t.Errorf("it wrote %d bytes, wanted what it read", buf.Len())
	}

	buf.Reset()
	if _, err := copyAtMost(&buf, strings.NewReader("1234"), 4); err != nil {
		t.Fatalf("four bytes into a limit of four came back as %v", err)
	}
	if buf.String() != "1234" {
		t.Errorf("it wrote %q", buf.String())
	}
}
