import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { BleDiscoveryModal } from "./BleDiscoveryModal";

function open(onClose = vi.fn()) {
  render(
    <BleDiscoveryModal
      show
      onClose={onClose}
      devices={[{ id: "AA:BB", name: "FS-TREADMILL" }]}
      isScanning={false}
      scanned
      scanError={null}
      adapterOff={false}
      connectingId={null}
      connectError={null}
      onScan={() => {}}
      onConnect={() => {}}
    />,
  );
  return onClose;
}

describe("BleDiscoveryModal", () => {
  it("is a labelled dialog that takes focus", () => {
    open();
    const dialog = screen.getByRole("dialog", { name: "HARDWARE_LINK" });
    expect(dialog.contains(document.activeElement)).toBe(true);
  });

  it("closes from its X, its one way out besides Escape", () => {
    const onClose = open();
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("names SCAN AGAIN when nothing was found", () => {
    render(
      <BleDiscoveryModal
        show
        onClose={() => {}}
        devices={[]}
        isScanning={false}
        scanned
        scanError={null}
        adapterOff={false}
        connectingId={null}
        connectError={null}
        onScan={() => {}}
        onConnect={() => {}}
      />,
    );
    expect(screen.getByText("Then press SCAN AGAIN.")).toBeInTheDocument();
  });

  it("names SCAN AGAIN after a failed scan, in place of Rust's generic try again", () => {
    render(
      <BleDiscoveryModal
        show
        onClose={() => {}}
        devices={[]}
        isScanning={false}
        scanned
        scanError="Could not reach your treadmill. Try again."
        adapterOff={false}
        connectingId={null}
        connectError={null}
        onScan={() => {}}
        onConnect={() => {}}
      />,
    );
    expect(screen.getByText("Could not reach your treadmill.")).toBeInTheDocument();
    expect(screen.getByText("Then press SCAN AGAIN.")).toBeInTheDocument();
  });
  it("closes on Escape", () => {
    const onClose = open();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledOnce();
  });
});
