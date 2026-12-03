### Overview

The Overview is a zoomed-out view of your workspaces and windows.
It lets you see what's going on at a glance, navigate, and drag windows around.

By default, the spatial stage shows a central workspace card, layered side previews
and a bottom workspace strip. Use the strip, arrow keys or scrolling to preview
another workspace; click the selected strip item again to enter it. The new
workspace button enters the empty desktop, while dropping a window on it creates
a workspace for that window. You can also click a card
or window, or press Enter, to enter. Escape returns to the original desktop. Drag
windows to organize or create workspaces.

Choose the classic vertical workspace strip with `overview { style "strip"; }`,
or select **经典纵向概览** on the settings center's appearance page. The videos below
show that classic strip. Expo and all-window search are independent of this choice.

<video controls src="https://github.com/user-attachments/assets/379a5d1f-acdb-4c11-b36c-e85fd91f0995">

https://github.com/user-attachments/assets/379a5d1f-acdb-4c11-b36c-e85fd91f0995

</video>

Open it with the `toggle-overview` bind, via the top-left hot corner, or using a touchpad four-finger swipe up.
While in the overview, all keyboard shortcuts keep working, while pointing devices get easier:

- Mouse: left click and drag windows to move them, right click and drag to scroll workspaces left/right, scroll to switch workspaces (no holding Mod required).
- Touchpad: two-finger scrolling that matches the normal three-finger gestures.
- Touchscreen: one-finger scrolling, or one-finger long press to move a window.

> [!TIP]
> The overview needs to draw a background under every workspace.
> So, layer-shell surfaces work this way: the *background* and *bottom* layers zoom out together with the workspaces, while the *top* and *overlay* layers remain on top of the overview.
>
> Put your bar on the *top* layer.

Drag-and-drop will scroll the workspaces up/down in the overview, and will activate a workspace when holding it for a moment.
Combined with the hot corner, this lets you do a mouse-only DnD across workspaces.

<video controls src="https://github.com/user-attachments/assets/5f09c5b7-ff40-462b-8b9c-f1b8073a2cbb">

https://github.com/user-attachments/assets/5f09c5b7-ff40-462b-8b9c-f1b8073a2cbb

</video>

You can also drag-and-drop a window to a new workspace above, below, or between existing workspaces.

<video controls src="https://github.com/user-attachments/assets/b76d5349-aa20-4889-ab90-0a51554c789d">

https://github.com/user-attachments/assets/b76d5349-aa20-4889-ab90-0a51554c789d

</video>

### Stage Manager

Stage Manager works inside one workspace rather than across workspaces. The
focused window owns the stage and fills the workspace at its real size; the
other windows of that workspace wait in a floating rail on the left edge. The
rail is hidden while you work and slides out when the pointer reaches the left
edge, showing live thumbnails as uniformly scaled copies of each window. The
cards rest turned into the screen and turn partway toward you on hover; the
strip reads as one rotated plane. When the strip is taller than 70% of the
working area it scrolls as an infinite ring, with the top and bottom cards
fading out; the wheel or Up/Down scrolls it. Hovering a thumbnail also shows a
close badge at its top-right corner; clicking the badge closes that window
without swapping the stage. Click a thumbnail elsewhere to swap windows: the
current window shrinks and folds into the rail while the clicked window takes
the stage and grows into place. Opening a new window, or switching Stage
Manager on, shrinks every window that leaves the stage into its thumbnail in
the rail instead of hiding it abruptly; switching Stage Manager off grows the
collected windows back out of the rail. Closing a collected window slides the
remaining thumbnails toward the new centre. The rail stays open for a few
seconds after the pointer leaves, including when the pointer moves to another
display, so it does not vanish while you are working elsewhere. The desktop
visible around the staged window stays interactive: files and folders can be
selected, dragged and right-clicked normally. The desktop context menu also
copies, cuts and pastes files (⌘C/⌘X/⌘V) inside the desktop, and “Open With”
opens a flyout listing the applications that claim the file's type; “Other
Applications…” opens a Spotlight-height app chooser with the same search and
keyboard controls, listing every installed application in a narrower,
scrollable sheet.

Window geometry, tiling layout, input coordinates and the wallpaper are never
changed; no window is minimized, so the Dock stays clean. The overview, Expo and
the all-window spread show every window again and the collection is rebuilt when
they close.

Enable it from the settings center's **调度中心** page or in the config:

```kdl
overview {
    stage-manager {
        on
    }
}
```

### Desktop

The desktop shows the files in the session's desktop folder. Icons can be
dragged to new grid positions and multi-selected files move as a group; the
saved order lives beside the Shell's other preferences, and **自动整理** in the
desktop context menu restores the default folder-first alphabetical grid.
Dropping a dragged icon onto a folder moves it inside.

File drags are native: icons can be dragged from the desktop into other
applications, and files or folders dragged in from another application are
copied onto the desktop, or into the folder under the pointer.

### Configuration

See the full documentation for the `overview {}` section [here](./Configuration:-Miscellaneous.md#overview).

You can set the zoom-out level like this:

```kdl
// Make workspaces four times smaller than normal in the overview.
overview {
    zoom 0.25
}
```

To change the color behind the workspaces, use the `backdrop-color` setting:

```kdl
// Make the backdrop light.
overview {
    backdrop-color "#777777"
}
```

You can also disable the hot corner:

```kdl
// Disable the hot corners.
gestures {
    hot-corners {
        off
    }
}
```

### Backdrop customization

Apart from setting a custom backdrop color like described above, you can also put a layer-shell wallpaper into the backdrop with a [layer rule](./Configuration:-Layer-Rules.md#place-within-backdrop), for example:

```kdl
// Put swaybg inside the overview backdrop.
layer-rule {
    match namespace="^wallpaper$"
    place-within-backdrop true
}
```

This will only work for *background* layer surfaces that ignore exclusive zones (typical for wallpaper tools).

You can run two different wallpaper tools (like swaybg and awww), one for the backdrop and one for the normal workspace background.
This way you could set the backdrop one to a blurred version of the wallpaper for a nice effect.

You can also combine this with a transparent background color if you don't like the wallpaper moving together with workspaces:

```kdl
// Make the wallpaper stationary, rather than moving with workspaces.
layer-rule {
    // This is for swaybg; change for other wallpaper tools.
    // Find the right namespace by running clarion msg layers.
    match namespace="^wallpaper$"
    place-within-backdrop true
}

// Set transparent workspace background color.
layout {
    background-color "transparent"
}

// Optionally, disable the workspace shadows in the overview.
overview {
    workspace-shadow {
        off
    }
}
```
