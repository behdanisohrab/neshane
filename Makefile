PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
MANDIR ?= $(PREFIX)/share/man/man1

.PHONY: all build install uninstall clean

all: build

build:
	cargo build --release

install: build
	install -d $(DESTDIR)$(BINDIR)
	install -d $(DESTDIR)$(MANDIR)
	install -m 755 target/release/neshane $(DESTDIR)$(BINDIR)/neshane
	install -m 644 man/neshane.1 $(DESTDIR)$(MANDIR)/neshane.1

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/neshane
	rm -f $(DESTDIR)$(MANDIR)/neshane.1

clean:
	cargo clean
