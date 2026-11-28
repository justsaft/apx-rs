PREFIX  ?= /usr
DESTDIR ?=
CARGO   ?= cargo
PROFILE ?= release

BIN_DIR    = $(DESTDIR)$(PREFIX)/bin
SHARE_DIR  = $(DESTDIR)$(PREFIX)/share
GUI_DIR    = crates/apx-gui
TARGET_DIR = target/$(if $(filter dev,$(PROFILE)),debug,$(PROFILE))
LINGUAS    = $(shell cat $(GUI_DIR)/po/LINGUAS)

all: build

build:
	$(CARGO) build --profile $(PROFILE) --workspace --locked

# Everything below only adds or replaces Apx's own files. Stacks, package
# managers and Distrobox (/usr/share/apx) stay with the system's apx data.
install: build
	install -Dm755 $(TARGET_DIR)/apx $(BIN_DIR)/apx
	install -Dm755 $(TARGET_DIR)/apx-gui $(BIN_DIR)/apx-gui
	install -d $(SHARE_DIR)/man/man1
	APX_ALLOW_ROOT=1 $(TARGET_DIR)/apx man > $(SHARE_DIR)/man/man1/apx.1
	chmod 644 $(SHARE_DIR)/man/man1/apx.1
	install -Dm644 /dev/stdin $(DESTDIR)/etc/apx/apx.json < config/apx.json
	msgfmt --desktop --template=$(GUI_DIR)/data/org.vanillaos.ApxGUI.desktop.in -d $(GUI_DIR)/po \
		-o $(SHARE_DIR)/applications/org.vanillaos.ApxGUI.desktop 2>/dev/null \
		|| install -Dm644 $(GUI_DIR)/data/org.vanillaos.ApxGUI.desktop.in $(SHARE_DIR)/applications/org.vanillaos.ApxGUI.desktop
	install -Dm644 $(GUI_DIR)/data/org.vanillaos.ApxGUI.appdata.xml.in $(SHARE_DIR)/metainfo/org.vanillaos.ApxGUI.appdata.xml
	cp -r $(GUI_DIR)/data/icons $(SHARE_DIR)/
	for lang in $(LINGUAS); do \
		install -d $(SHARE_DIR)/locale/$$lang/LC_MESSAGES; \
		msgfmt -o $(SHARE_DIR)/locale/$$lang/LC_MESSAGES/apx_gui.mo $(GUI_DIR)/po/$$lang.po; \
	done

uninstall:
	rm -f $(BIN_DIR)/apx $(BIN_DIR)/apx-gui $(SHARE_DIR)/man/man1/apx.1
	rm -f $(SHARE_DIR)/applications/org.vanillaos.ApxGUI.desktop $(SHARE_DIR)/metainfo/org.vanillaos.ApxGUI.appdata.xml
	rm -f $(SHARE_DIR)/icons/hicolor/scalable/apps/org.vanillaos.ApxGUI.svg
	rm -f $(SHARE_DIR)/icons/hicolor/symbolic/apps/org.vanillaos.ApxGUI-symbolic.svg
	rm -f $(SHARE_DIR)/locale/*/LC_MESSAGES/apx_gui.mo

test:
	$(CARGO) test --workspace --locked

clean:
	$(CARGO) clean

.PHONY: all build install uninstall test clean
