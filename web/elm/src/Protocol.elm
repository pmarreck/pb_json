module Protocol exposing (Conversion, Diagnostic, Execution, Reply(..), replyDecoder, route)

import Json.Decode as D exposing (Decoder)


type alias Conversion =
    { value : String, exact : Bool }


type alias Execution =
    { status : Int, stdout : String, stderr : String, binary : Bool, file : Maybe String }


type alias Diagnostic =
    { line : Int, column : Int, offset : Int, message : String }


type Reply
    = Converted Conversion
    | Invalid Diagnostic
    | Finished Execution
    | Loaded String
    | Copied Bool
    | Failed String


atLeast : Int -> Decoder Int
atLeast lower =
    D.int
        |> D.andThen
            (\n ->
                if n >= lower then
                    D.succeed n

                else
                    D.fail "Number out of range"
            )


replyDecoder : Decoder Reply
replyDecoder =
    D.field "tag" D.string
        |> D.andThen
            (\tag ->
                case tag of
                    "converted" ->
                        D.map2 Conversion (D.field "value" D.string) (D.field "exact" D.bool)
                            |> D.map Converted

                    "invalid" ->
                        D.map4 Diagnostic
                            (D.field "line" (atLeast 1))
                            (D.field "column" (atLeast 1))
                            (D.field "offset" (atLeast 0))
                            (D.field "error" D.string)
                            |> D.map Invalid

                    "finished" ->
                        D.map5 Execution
                            (D.field "status" (atLeast 0))
                            (D.field "stdout" D.string)
                            (D.field "stderr" D.string)
                            (D.field "binary" D.bool)
                            (D.field "file" (D.nullable D.string))
                            |> D.map Finished

                    "loaded" ->
                        D.map Loaded (D.field "text" D.string)

                    "copied" ->
                        D.map Copied (D.field "success" D.bool)

                    "failed" ->
                        D.map Failed (D.field "error" D.string)

                    _ ->
                        D.fail "Unknown worker response"
            )


{-| Check the ID before inspecting a potentially stale payload.
-}
route : List Int -> D.Value -> Result D.Error (Maybe ( Int, Reply ))
route active value =
    D.decodeValue (D.field "id" (atLeast 1)) value
        |> Result.andThen
            (\request ->
                if List.member request active then
                    D.decodeValue replyDecoder value |> Result.map (\reply -> Just ( request, reply ))

                else
                    Ok Nothing
            )
