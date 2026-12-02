fn main() {
    // Icono embebido en el .exe: lo usan el Explorador, el menú Inicio y la barra de tareas.
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("no se pudo embeber el icono de Windows");
    }
}
