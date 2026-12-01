use std::collections::HashMap;

use bollard::{
    Docker,
    models::ImageSummary,
    query_parameters::{ListImagesOptions, PruneImagesOptionsBuilder, RemoveImageOptionsBuilder},
};

use crate::{CoreError, model::ImageInfo};

pub async fn list(docker: &Docker) -> Result<Vec<ImageSummary>, CoreError> {
    Ok(docker.list_images(None::<ListImagesOptions>).await?)
}

pub async fn remove(docker: &Docker, id: &str, force: bool) -> Result<(), CoreError> {
    let options = RemoveImageOptionsBuilder::new().force(force).build();
    docker.remove_image(id, Some(options), None).await?;
    Ok(())
}

pub async fn prune(docker: &Docker) -> Result<i64, CoreError> {
    let filters = HashMap::from([("dangling", vec!["true"])]);
    let options = PruneImagesOptionsBuilder::new().filters(&filters).build();
    let result = docker.prune_images(Some(options)).await?;
    Ok(result.space_reclaimed.unwrap_or(0))
}

/// O campo `Containers` da API vem -1 (não calculado), então a contagem vem da lista de containers.
pub fn to_info(image: ImageSummary, used_by: &HashMap<&str, i64>) -> ImageInfo {
    ImageInfo {
        containers: used_by.get(image.id.as_str()).copied().unwrap_or(0),
        id: image.id,
        tags: image.repo_tags,
        size: image.size,
        created: image.created,
    }
}
