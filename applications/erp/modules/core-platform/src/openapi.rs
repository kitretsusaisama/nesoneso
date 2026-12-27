use eghil_framework::ModuleManifest;
use serde_json::{json, Map, Value};

/// Build an OpenAPI 3.1 document from a module's declared route contracts.
pub fn build_openapi(manifest: &ModuleManifest) -> Value {
    let mut paths = Map::new();
    for route in &manifest.routes {
        let method = route.method.to_ascii_lowercase();
        let entry = paths
            .entry(route.path.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(object) = entry.as_object_mut() {
            object.insert(
                method,
                json!({
                    "operationId": route.operation,
                    "x-eghil-capability": route.capability,
                    "responses": {
                        "200": { "description": "Success" },
                        "201": { "description": "Created" },
                        "400": { "description": "Bad request" },
                        "401": { "description": "Unauthenticated" },
                        "403": { "description": "Forbidden" },
                        "422": { "description": "Validation error" }
                    }
                }),
            );
        }
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "EGHIL ERP API",
            "version": manifest.module.version,
            "description": manifest.module.description
        },
        "paths": paths
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_contracts_become_openapi_paths() {
        let manifest = crate::module_manifest();
        let document = build_openapi(&manifest);
        assert_eq!(document["openapi"], "3.1.0");
        assert!(document["paths"]["/api/v1/warehouses"]["get"].is_object());
        assert!(document["paths"]["/api/v1/warehouses"]["post"].is_object());
    }
}
