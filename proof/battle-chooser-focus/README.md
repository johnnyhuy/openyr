Battle chooser keyboard focus regression (#625)

The application composed both frames at 1280x800 with one authored Battle row
and a synthetic preview. The frames use fallback art.

- battle-focus-01-cancel.png shows the Cancel button underlined after Tab.
- battle-focus-02-list.png shows the same selection after focus returns to the list.
  The pixel comparison checks that only the Cancel underline disappears.

The terminal recordings retain the failing baseline and the passing native
handler checks at all three sizes, with both pending and ready previews.
