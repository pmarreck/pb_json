module Tests exposing (tests)

import Arguments
import Console
import Document
import Editor
import Expect
import Json.Decode as Decode
import Json.Encode as Encode
import Protocol
import Test exposing (Test, describe, test)


tests : Test
tests =
    describe "PB JSON"
        [ test "UTF-8, not UTF-16" <|
            \_ -> Expect.equal ( 9, "EF 80 80 C2 B6" ) ( Document.size "🤖雪¶", Document.hex "\u{F000}¶" )
        , test "size comparisons" <|
            \_ ->
                Expect.equal [ "PB +9 bytes (6.9% larger)", "PB −1 byte (10.0% smaller)", "Same UTF-8 size" ]
                    [ Document.difference 131 140, Document.difference 10 9, Document.difference 37 37 ]
        , test "grouped pointers and an empty argument" <|
            \_ -> Expect.equal (Ok [ "extract", "--pointer", "/a b", "" ]) (Arguments.parse "extract --pointer '/a b' \"\"")
        , test "unterminated quote" <|
            \_ -> Expect.err (Arguments.parse "extract --pointer '")
        , test "reject malformed or missing responses" <|
            \_ ->
                [ "{}"
                , "{\"tag\":\"converted\",\"value\":1,\"exact\":true}"
                , "{\"tag\":\"failed\",\"error\":null}"
                , "{\"tag\":\"finished\",\"status\":-1,\"stdout\":\"\",\"stderr\":\"\",\"binary\":false,\"file\":null}"
                , "{\"tag\":\"finished\",\"status\":0,\"stdout\":\"\",\"stderr\":\"\",\"binary\":false,\"file\":42}"
                ]
                    |> List.map (Decode.decodeString Protocol.replyDecoder >> Result.toMaybe)
                    |> Expect.equal (List.repeat 5 Nothing)
        , test "extract submits the visible example and preserves the previous draft" <|
            \_ ->
                let
                    draft : Console.Model
                    draft =
                        Console.init "null" |> Console.update 2 "null" (Console.EditInput "42") |> Tuple.first

                    ( example, request ) =
                        Console.update 3 "null" Console.ExtractBytes draft

                    submitted : Decode.Decoder ( List String, String )
                    submitted =
                        Decode.map2 Tuple.pair
                            (Decode.field "args" (Decode.list Decode.string))
                            (Decode.field "text" Decode.string)
                in
                Expect.equal
                    ( Ok ( [ "extract", "--pointer", "/binary" ], example.stdin ), draft )
                    ( Decode.decodeValue submitted request, Console.update 4 "null" Console.Restore example |> Tuple.first )
        , test "editing cancels any in-flight command" <|
            \_ ->
                let
                    run : Console.Model
                    run =
                        Console.init "null" |> Console.update 2 "null" Console.Run |> Tuple.first

                    edited : Console.Model
                    edited =
                        Console.update 3 "null" (Console.EditInput "true") run |> Tuple.first
                in
                Expect.equal ( Just 2, Nothing ) ( Console.active run, Console.active edited )
        , test "stale editor replies cannot reach the UI" <|
            \_ ->
                let
                    pending : Editor.Model
                    pending =
                        Editor.init "null" "null"
                            |> Editor.update 3 { plain = "null", sample = "true" } Editor.Reset
                            |> Tuple.first
                in
                Protocol.route (Editor.active pending) (Encode.object [ ( "id", Encode.int 2 ) ])
                    |> Expect.equal (Ok Nothing)
        ]
