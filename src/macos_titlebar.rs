//! Reposiciona los botones nativos rojo/amarillo/verde de macOS para que
//! queden centrados verticalmente en la barra superior propia de la app.
//!
//! winit 0.30 no expone API para moverlos, así que se ajusta la jerarquía de
//! AppKit directamente: NSTitlebarContainerView → NSTitlebarView → botones.
//! Todo el código `unsafe` está aislado aquí.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSWindow, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// Deja los semáforos con su centro a `barra / 2` pt del borde superior de la
/// ventana. Es idempotente: sólo escribe frames cuando difieren de lo deseado,
/// así que se puede llamar en cada cuadro sin coste apreciable. En pantalla
/// completa no hace nada (los botones están ocultos).
pub fn centrar_semaforo(barra: f64) {
    // AppKit sólo se toca desde el hilo principal (el de `ui` de eframe).
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    for ventana in app.windows().iter() {
        centrar_en_ventana(&ventana, barra);
    }
}

fn centrar_en_ventana(ventana: &NSWindow, barra: f64) {
    if ventana.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return;
    }
    let Some(cerrar) = ventana.standardWindowButton(NSWindowButton::CloseButton) else {
        return;
    };
    // Vista de la barra de título (padre de los botones) y su contenedor.
    let Some(vista) = (unsafe { cerrar.superview() }) else {
        return;
    };
    let Some(contenedor) = (unsafe { vista.superview() }) else {
        return;
    };
    let ancho = ventana.frame().size.width;
    let alto_ventana = ventana.frame().size.height;

    // El contenedor ocupa la franja superior de la ventana con la altura de la
    // barra (AppKit usa origen abajo-izquierda).
    let marco = NSRect::new(NSPoint::new(0.0, alto_ventana - barra), NSSize::new(ancho, barra));
    if distinto(contenedor.frame(), marco) {
        contenedor.setFrame(marco);
    }
    let marco_vista = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(ancho, barra));
    if distinto(vista.frame(), marco_vista) {
        vista.setFrame(marco_vista);
    }

    // Cada botón conserva su x y se centra en y.
    for tipo in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let Some(boton) = ventana.standardWindowButton(tipo) else {
            continue;
        };
        let f = boton.frame();
        let y = ((barra - f.size.height) / 2.0).round();
        if (f.origin.y - y).abs() > 0.01 {
            boton.setFrameOrigin(NSPoint::new(f.origin.x, y));
        }
    }
}

fn distinto(a: NSRect, b: NSRect) -> bool {
    (a.origin.x - b.origin.x).abs() > 0.01
        || (a.origin.y - b.origin.y).abs() > 0.01
        || (a.size.width - b.size.width).abs() > 0.01
        || (a.size.height - b.size.height).abs() > 0.01
}
