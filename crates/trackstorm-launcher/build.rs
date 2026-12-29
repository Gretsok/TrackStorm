//! Sous Windows, donne au lanceur l'icône de l'application : c'est lui qu'on ouvre.

fn main() {
    println!("cargo::rerun-if-changed=../trackstorm-app/assets/icon.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../trackstorm-app/assets/icon.ico")
            .set("ProductName", "TrackStorm")
            .set("FileDescription", "TrackStorm");
        if let Err(error) = resource.compile() {
            println!("cargo::warning=icône du lanceur absente : {error}");
        }
    }
}
