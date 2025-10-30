// SPDX-License-Identifier: GPL-2.0-only
#[cfg(test)]
pub(crate) mod testing {
    use std::fmt::Debug;
    use std::future::Future;
    use std::sync::Arc;

    use axum::Json;

    use scl_lib::api_objects::SclObject;

    use crate::api::v1::response::{ErrorResponse, ResponseValueTypeValue};
    use crate::api::ServerState;
    use crate::db::synchronized_access::test::{
        prepare_list_all_test_data, prepare_show_one_test_data,
    };

    pub async fn unit_test_check_endpoint_against_data<DataType, ReturnType, ResponseType>(
        data_path: &str,
        called_endpoint: fn(Arc<ServerState>) -> ReturnType,
    ) where
        DataType: SclObject + Debug,
        ResponseType: ResponseValueTypeValue<Json<DataType>>,
        ReturnType: Future<Output = Result<ResponseType, ErrorResponse>>,
    {
        let (expected, mock): (DataType, _) = prepare_show_one_test_data(data_path);
        let server_state = Arc::new(ServerState::default_with(mock.into()));

        let actual = called_endpoint(server_state).await.unwrap();

        let actual = &actual.value().0;

        assert_eq!(actual, &expected);
    }

    pub async fn unit_test_check_endpoint_against_all_data<DataType, ReturnType, ResponseType>(
        data_path: &str,
        called_endpoint: fn(Arc<ServerState>) -> ReturnType,
    ) where
        DataType: SclObject + Debug,
        ResponseType: ResponseValueTypeValue<Json<Vec<DataType>>>,
        ReturnType: Future<Output = Result<ResponseType, ErrorResponse>>,
    {
        let (expected, mock): (Vec<DataType>, _) = prepare_list_all_test_data(data_path);
        let server_state = Arc::new(ServerState::default_with(mock.into()));

        let actual = called_endpoint(server_state).await.unwrap();

        let actual = &actual.value().0;

        assert_eq!(actual, &expected);
    }
}
