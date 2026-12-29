//! Sous Windows, donne à l'exécutable son icône et ce que montrent ses propriétés.

fn main() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/icon.ico")
            .set("ProductName", "TrackStorm")
            .set("FileDescription", "TrackStorm");
        // Sans les outils de Windows, l'application se compile quand même : elle n'a que son icône
        // de fenêtre.
        if let Err(error) = resource.compile() {
            println!("cargo::warning=icône de l'exécutable absente : {error}");
        }
    }
}
