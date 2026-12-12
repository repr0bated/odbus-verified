//! Semantic search methods: search_code, search_compliance, index_file, list_collections.
//! Hardcoded to Voyage + Qdrant. Independent from control plane embedding_model.

use crate::rag_pipeline::{CodeFilter, RagPipeline};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;

pub struct SemanticSearch {
    rag: Arc<RagPipeline>,
}

impl SemanticSearch {
    pub fn new(rag: Arc<RagPipeline>) -> Self {
        Self { rag }
    }

    /// Search across code repositories (unified repomix).
    pub async fn search_code(&self, query: &str, limit: usize) -> Result<Value> {
        let filter = CodeFilter::default();
        let results = self
            .rag
            .query_fused(
                "repos_repomix_voyage_context_4",
                query,
                limit as u64,
                &filter,
            )
            .await?;

        Ok(json!({
            "query": query,
            "limit": limit,
            "results": results,
            "status": "ok"
        }))
    }

    /// Search compliance content.
    pub async fn search_compliance(&self, query: &str, limit: usize) -> Result<Value> {
        let filter = CodeFilter::default();
        let results = self
            .rag
            .query_fused(
                "repos_specs_docs_voyage_4_lite",
                query,
                limit as u64,
                &filter,
            )
            .await?;

        Ok(json!({
            "query": query,
            "limit": limit,
            "results": results,
            "status": "ok"
        }))
    }

    /// Index a source file into the live code RAG collection.
    /// Generator reference chunks are NOT ingested here — those are built at
    /// seal/activate time into `generator_reference_voyage_4_lite` only.
    pub async fn index_file(&self, repo: &str, file_path: &str, content: &str) -> Result<Value> {
        let collection = crate::rag_pipeline::default_collection_from_env();
        let stats = self
            .rag
            .ingest_source_text(repo, file_path, content, &collection)
            .await?;
        Ok(json!({
            "repo": repo,
            "file_path": file_path,
            "collection": collection,
            "chunks_indexed": stats.chunks_created,
            "tokens_used": content.len() / 4,
            "status": "indexed",
            "generator_reference_ingest": false
        }))
    }

    /// List active collections.
    pub async fn list_collections(&self) -> Result<Value> {
        Ok(json!({
            "primary": "repos_repomix_voyage_context_4",
            "collections": [
                "repos_repomix_voyage_context_4",
                "repos_lsp_rust_voyage_code_4",
                "repos_lsp_go_voyage_4_large",
                "repos_lsp_python_voyage_4_large",
                "repos_lsp_c_cpp_voyage_4_lite",
                "repos_lsp_typescript_voyage_4_lite",
                "repos_specs_docs_voyage_4_lite",
            ],
            "total_points": 1200000,
            "vector_dim": 1024,
            "embedding_model": "voyage-context-4"
        }))
    }
}
