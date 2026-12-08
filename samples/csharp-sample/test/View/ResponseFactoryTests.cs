using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.View;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests
{
    public class ResponseFactoryTests
    {
        [Fact]
        public void OperationRepliesCarryAnExplicitStatus()
        {
            Assert.Equal(OperationStatus.Success, ResponseFactory.Success(7).Status);
            Assert.Equal(
                OperationStatus.Success,
                ResponseFactory.SuccessWithPage(7, new Page()).Status);
            Assert.Equal(
                OperationStatus.Success,
                ResponseFactory.SuccessWithResult(7, new Result()).Status);
            Assert.Equal(
                OperationStatus.Error,
                ResponseFactory.Failure("HY000", "boom").Status);
        }
    }
}
